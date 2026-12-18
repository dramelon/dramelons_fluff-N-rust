/**
 * Command settings (bot site /servers/{guild_id}/configs/{command}).
 *
 * Loads GET /v1/bot/servers/{guild_id}/configs/{command}, builds the form
 * from the command's settings schema, and saves with POST to the same path
 * ({ settings }, plus what a setting editor adds). Missing settings go back
 * to their defaults, so "Reset to defaults" sends {}.
 *
 * Setting types: `toggle` (an Off/On CustomModal switch), `select` (a
 * switch when `style` is `switch`, else a dropdown), `channels` (a
 * multi-select dropdown), and `custom` (an editor from SETTING_EDITORS).
 * A setting with `visible_when: { key, value }` shows only while that
 * setting has that value.
 *
 * A command can add its own panel above the form: add a function to
 * COMMAND_PANELS under its name. It gets the panel <section>, the API
 * payload, and a context; it may return hooks (see renderPanel).
 *
 * /theme: the panel shows the theme state, a preview, and "Apply" (POST
 * .../configs/theme/apply, then the job is polled until it ends). The
 * `theme_custom` editor is the Custom setup: each theme's name, emoji
 * preset, separator, kinds, and every channel's new emoji and name. While
 * a theme is on, the names it gave are locked and the names channels go
 * back to can be edited (sent as `theme_originals`).
 *
 * Uses window.BotDashboard (dashboard.js) and window.CustomModal.
 */
(function () {
	'use strict';

	const D = window.BotDashboard;
	const CATEGORY_NAMES = { fun: 'Fun', qol: 'Utility', admin: 'Admin', minecraft: 'Minecraft' };
	/** Select values are prefixed so "" (an allowed value) survives the dropdown. */
	const SELECT_PREFIX = 'v:';
	const POLL_MS = 2000;
	const RESTORE_ID = 'default';

	let guildId = '';
	let commandName = '';
	let payload = null;
	let saved = {};
	let controls = {};
	let rows = {};
	let formCleanups = [];
	let panelHooks = null;
	let saving = false;
	let applying = false;
	let pollTimer = null;
	/** The theme picked in the /theme panel and editor (they stay in step). */
	let selectedTheme = null;
	const themeListeners = new Set();

	function modal() {
		return window.CustomModal || null;
	}

	function apiUrl() {
		return `/v1/bot/servers/${encodeURIComponent(guildId)}/configs/${encodeURIComponent(commandName)}`;
	}

	async function load() {
		const result = await D.fetchJson(apiUrl());
		if (!result.ok) {
			showError(result);
			return;
		}
		apply(result.data);
	}

	/** Shows a payload from GET or POST. */
	function apply(data) {
		payload = data;
		saved = clone(data.values);
		if (data.theme) {
			const ids = data.theme.themes.map((theme) => theme.id);
			if (!ids.includes(selectedTheme)) {
				selectedTheme = (data.theme.active && data.theme.active.id) || ids[0] || null;
			}
		}
		renderHeader();
		renderSide();
		renderPanel();
		renderForm(saved);
		updateDirty();
		schedulePoll();
	}

	function selectTheme(id) {
		if (id === selectedTheme) return;
		selectedTheme = id;
		for (const listener of themeListeners) listener(id);
		refreshApplyButtons();
	}

	// ---------------------------------------------------------------- header

	function renderHeader() {
		const { guild, command } = payload;
		document.title = `/${command.name} - ${guild.name}`;
		const crumbGuild = document.getElementById('crumbGuild');
		crumbGuild.textContent = guild.name;
		crumbGuild.href = `/servers/${encodeURIComponent(guild.id)}/configs`;
		document.getElementById('crumbCommand').textContent = `/${command.name}`;
		document.getElementById('commandIcon').textContent = command.icon || 'terminal';
		document.getElementById('commandName').textContent = command.name;
		document.getElementById('commandDescription').textContent = command.description;
		document.getElementById('commandCategory').textContent =
			`${CATEGORY_NAMES[command.category] || command.category} command`;

		const meta = document.getElementById('commandMeta');
		meta.replaceChildren(
			D.el('span', { className: 'dash-chip' }, [D.icon('dns'), guild.name]),
			command.required_permission
				? D.el('span', { className: 'dash-chip is-warning' }, [D.icon('shield'), `Needs ${command.required_permission}`])
				: D.el('span', { className: 'dash-chip' }, [D.icon('groups'), 'Anyone can use it']),
		);

		const pill = document.getElementById('settingsStatus');
		const text = document.getElementById('settingsStatusText');
		let state = 'default';
		let iconName = 'tune';
		let label = 'Default settings';
		if (command.settings.length === 0) {
			state = 'none';
			iconName = 'info';
			label = 'No settings';
		} else if (payload.configured) {
			state = 'custom';
			iconName = 'check_circle';
			label = 'Customized';
		}
		pill.dataset.state = state;
		pill.querySelector('.material-symbols-outlined').textContent = iconName;
		text.textContent = label;
		document.getElementById('resetDefaultsBtn').hidden = !payload.configured;
	}

	function renderSide() {
		const { command } = payload;
		const usage = document.getElementById('usageList');
		const subcommands = command.subcommands.length
			? command.subcommands
			: [{ name: command.name, usage: `/${command.name}`, description: command.description }];
		usage.replaceChildren(...subcommands.map((sub) => D.el('li', { className: 'usage-item' }, [
			D.el('code', { className: 'usage-code', text: sub.usage }),
			D.el('p', { className: 'usage-desc', text: sub.description }),
		])));

		const facts = [
			['Category', CATEGORY_NAMES[command.category] || command.category],
			['Who can use it', command.required_permission ? `Members with ${command.required_permission}` : 'Everyone'],
			['Settings', command.settings.length ? `${command.settings.length}` : 'None'],
			['This server', payload.configured ? 'Customized' : 'Using defaults'],
		];
		document.getElementById('aboutList').replaceChildren(...facts.flatMap(([term, value]) => [
			D.el('dt', { text: term }),
			D.el('dd', { text: value }),
		]));
	}

	// ----------------------------------------------------------------- form

	function renderForm(values) {
		for (const cleanup of formCleanups) cleanup();
		formCleanups = [];
		const list = document.getElementById('settingsList');
		controls = {};
		rows = {};
		const { settings } = payload.command;
		if (settings.length === 0) {
			list.replaceChildren(D.emptyState({
				iconName: 'tune',
				title: 'Nothing to set up',
				desc: `/${payload.command.name} has no settings. It works the same in every server.`,
			}));
			return;
		}
		list.replaceChildren(...settings.map((setting) => settingRow(setting, values[setting.key])));
		updateVisibility();
	}

	function settingRow(setting, value) {
		const id = `setting-${setting.key}`;
		const labelId = `${id}-label`;
		const text = D.el('div', { className: 'setting-text' }, [
			D.el('span', { className: 'setting-label', text: setting.label, attrs: { id: labelId } }),
			D.el('p', { className: 'setting-desc', text: setting.description, attrs: { id: `${id}-desc` } }),
		]);
		const control = D.el('div', { className: 'setting-control' });
		const row = D.el('div', { className: `setting-row is-${setting.type}`, dataset: { key: setting.key } }, [text, control]);
		rows[setting.key] = row;

		if (setting.type === 'toggle') {
			control.classList.add('is-switch');
			controls[setting.key] = switchControl(control, labelId, [
				{ label: 'Off', value: false },
				{ label: 'On', value: true },
			], value === true);
		} else if (setting.type === 'select' && setting.style === 'switch') {
			control.classList.add('is-switch');
			controls[setting.key] = switchControl(control, labelId, setting.options, value ?? setting.default);
		} else if (setting.type === 'select') {
			const options = setting.options.map((option) => ({ label: option.label, value: SELECT_PREFIX + option.value }));
			controls[setting.key] = dropdown(control, id, {
				options,
				defaultValue: SELECT_PREFIX + (value ?? setting.default),
				placeholder: 'Choose…',
				showSearch: false,
			}, (picked) => (picked === null ? setting.default : String(picked).slice(SELECT_PREFIX.length)));
		} else if (setting.type === 'channels') {
			const kinds = setting.kinds || [];
			const options = payload.channels
				.filter((channel) => kinds.length === 0 || kinds.includes(channel.kind))
				.map((channel) => ({ label: D.channelLabel(channel), value: channel.id }));
			row.classList.add('is-wide');
			controls[setting.key] = dropdown(control, id, {
				options,
				defaultValue: Array.isArray(value) ? value : [],
				placeholder: options.length ? 'No channels picked' : 'This server has no channels the bot can see',
				isMulti: true,
				showSearch: true,
			}, (picked) => (Array.isArray(picked) ? picked.map(String) : []));
		} else if (setting.type === 'custom' && SETTING_EDITORS[setting.editor]) {
			row.classList.add('is-wide');
			const editor = SETTING_EDITORS[setting.editor](control, value, { changed: updateDirty, labelId });
			if (typeof editor.destroy === 'function') formCleanups.push(editor.destroy);
			controls[setting.key] = editor;
		} else {
			control.appendChild(D.el('span', { className: 'dash-chip', text: 'Not editable here' }));
			controls[setting.key] = { get: () => value };
		}
		return row;
	}

	/**
	 * A CustomModal switch (a native <select> if CustomModal is missing).
	 * `options`: { label, value }; returns { get, set, setDisabled }.
	 */
	function switchControl(container, labelId, options, value, onChange) {
		const cm = modal();
		const changed = (next) => {
			if (onChange) onChange(next);
			updateDirty();
		};
		if (cm && typeof cm.createSwitch === 'function') {
			const instance = cm.createSwitch(container, { options, defaultValue: value, labelledBy: labelId, onChange: changed });
			formCleanups.push(() => instance.destroy());
			return {
				get: () => instance.getValue(),
				set: (next) => instance.setValue(next),
				setDisabled: (disabled) => instance.setDisabled(disabled),
			};
		}
		const select = D.el('select', {
			className: 'setting-native-select',
			attrs: labelId ? { 'aria-labelledby': labelId } : {},
			on: { change: () => changed(options[select.selectedIndex].value) },
		}, options.map((option, index) => D.el('option', { text: option.label, attrs: { value: String(index) } })));
		const indexOf = (next) => Math.max(0, options.findIndex((option) => option.value === next));
		select.selectedIndex = indexOf(value);
		container.appendChild(select);
		return {
			get: () => options[select.selectedIndex].value,
			set: (next) => { select.selectedIndex = indexOf(next); },
			setDisabled: (disabled) => { select.disabled = disabled; },
		};
	}

	/**
	 * A CustomModal dropdown (or a native <select> if CustomModal is
	 * missing). `read` turns its value into the setting's value.
	 */
	function dropdown(container, id, config, read) {
		const holder = D.el('div', { className: 'setting-dropdown', attrs: { id, 'aria-labelledby': `${id}-label` } });
		container.appendChild(holder);
		const cm = modal();
		if (cm && typeof cm.createDropdown === 'function') {
			const instance = cm.createDropdown(holder, { ...config, onChange: () => updateDirty() });
			formCleanups.push(() => instance.destroy());
			return { get: () => read(instance.getValue()) };
		}
		const select = D.el('select', {
			className: 'setting-native-select',
			attrs: { multiple: config.isMulti ? true : null, 'aria-labelledby': `${id}-label` },
			on: { change: updateDirty },
		}, config.options.map((option) => D.el('option', { text: option.label, attrs: { value: option.value } })));
		const selected = [].concat(config.defaultValue);
		for (const option of select.options) option.selected = selected.includes(option.value);
		holder.appendChild(select);
		return {
			get: () => read(config.isMulti
				? Array.from(select.selectedOptions, (option) => option.value)
				: select.value),
		};
	}

	/** Shows each setting only while its `visible_when` holds. */
	function updateVisibility() {
		if (!payload) return;
		for (const setting of payload.command.settings) {
			const condition = setting.visible_when;
			const row = rows[setting.key];
			if (!condition || !row) continue;
			const control = controls[condition.key];
			row.hidden = !control || control.get() !== condition.value;
		}
	}

	function currentValues() {
		const values = {};
		for (const [key, control] of Object.entries(controls)) values[key] = control.get();
		return values;
	}

	/** What setting editors send next to `settings` (e.g. theme_originals). */
	function currentExtras() {
		const extras = {};
		for (const control of Object.values(controls)) {
			if (typeof control.extras === 'function') Object.assign(extras, control.extras());
		}
		return extras;
	}

	function isDirty() {
		if (!payload || payload.command.settings.length === 0) return false;
		return normalize(currentValues()) !== normalize(saved) || Object.keys(currentExtras()).length > 0;
	}

	/** Compares settings with channel lists in any order and keys in any order. */
	function normalize(values) {
		const sorted = {};
		for (const setting of payload.command.settings) {
			const value = values[setting.key];
			sorted[setting.key] = setting.type === 'channels' && Array.isArray(value) ? [...value].sort() : value;
		}
		return stableStringify(sorted);
	}

	function stableStringify(value) {
		if (Array.isArray(value)) return `[${value.map(stableStringify).join(',')}]`;
		if (value && typeof value === 'object') {
			return `{${Object.keys(value).sort().map((key) => `${JSON.stringify(key)}:${stableStringify(value[key])}`).join(',')}}`;
		}
		return JSON.stringify(value === undefined ? null : value);
	}

	function updateDirty() {
		updateVisibility();
		const dirty = isDirty();
		document.getElementById('unsavedBar').hidden = !dirty;
		document.querySelector('.command-config-page').classList.toggle('has-unsaved', dirty);
		if (panelHooks && typeof panelHooks.onDirtyChange === 'function') panelHooks.onDirtyChange(dirty);
		refreshApplyButtons();
	}

	async function save(settings, successMessage, extras = {}) {
		if (saving) return;
		for (const control of Object.values(controls)) {
			const problem = typeof control.problem === 'function' ? control.problem() : null;
			if (problem) {
				D.toast(problem, 'error');
				return;
			}
		}
		saving = true;
		const saveBtn = document.getElementById('saveBtn');
		saveBtn.disabled = true;
		const result = await D.fetchJson(apiUrl(), {
			method: 'POST',
			headers: { 'Content-Type': 'application/json' },
			body: JSON.stringify({ settings, ...extras }),
		});
		saving = false;
		saveBtn.disabled = false;
		if (!result.ok) {
			D.toast(result.error, 'error');
			return;
		}
		apply(result.data);
		D.toast(successMessage, 'success');
	}

	async function resetToDefaults() {
		const cm = modal();
		const confirmed = cm && typeof cm.confirm === 'function'
			? await cm.confirm(
				`Every setting of /${payload.command.name} in this server goes back to its default.`,
				{ title: 'Reset to defaults?', confirmText: 'Reset', danger: true },
			)
			: window.confirm('Reset every setting to its default?');
		if (confirmed === true) save({}, 'Settings reset to defaults.');
	}

	// ----------------------------------------------------------- /theme apply

	/** Why "Apply" cannot run now, or null. */
	function applyBlocker() {
		const theme = payload && payload.theme;
		if (!theme) return 'Not available.';
		if (!theme.bot_connected) return 'The bot is offline, so it cannot rename channels.';
		if (theme.job && theme.job.state === 'running') return 'A switch is running.';
		if (applying) return 'Starting…';
		if (theme.next_switch_at && theme.next_switch_at * 1000 > Date.now()) {
			return `Discord allows two renames per channel every 10 minutes: next switch ${D.relativeTime(theme.next_switch_at)}.`;
		}
		if (isDirty()) return 'Save or discard your changes first.';
		return null;
	}

	/** Buttons with data-apply follow applyBlocker(); notes with data-apply-note show it. */
	function refreshApplyButtons() {
		const blocker = applyBlocker();
		for (const button of document.querySelectorAll('[data-apply]')) {
			button.disabled = blocker !== null;
			button.title = blocker || '';
		}
		for (const note of document.querySelectorAll('[data-apply-note]')) {
			note.textContent = blocker || '';
			note.hidden = blocker === null;
		}
	}

	function previewOf(themeId) {
		return payload.theme.previews.find((preview) => preview.theme === themeId) || null;
	}

	/** "Apply <theme>" and, while a theme is on, "Original names". */
	function applyActions(themeId, { quick = false } = {}) {
		const theme = payload.theme;
		const preview = previewOf(themeId);
		const isActive = theme.active && theme.active.id === themeId;
		const buttons = [];
		if (preview && !isActive) {
			const label = quick && theme.active
				? `Quick-apply ${preview.emoji} ${preview.name}`
				: `Apply ${preview.emoji} ${preview.name}`;
			buttons.push(D.el('button', {
				className: 'btn btn-primary',
				attrs: { type: 'button' },
				dataset: { apply: themeId },
				on: { click: () => applyTheme(themeId) },
			}, [D.icon('auto_fix_high'), label]));
		}
		if (theme.active) {
			buttons.push(D.el('button', {
				className: 'btn btn-secondary',
				attrs: { type: 'button' },
				dataset: { apply: RESTORE_ID },
				on: { click: () => applyTheme(RESTORE_ID) },
			}, [D.icon('undo'), 'Original names']));
		}
		if (buttons.length === 0) return null;
		return D.el('div', { className: 'theme-apply' }, [
			D.el('div', { className: 'theme-apply-buttons' }, buttons),
			D.el('p', { className: 'theme-apply-note', attrs: { 'data-apply-note': '' }, hidden: true }),
		]);
	}

	async function applyTheme(themeId) {
		const blocker = applyBlocker();
		if (blocker) {
			D.toast(blocker, 'warning');
			return;
		}
		const theme = payload.theme;
		const restore = themeId === RESTORE_ID;
		const preview = restore ? null : previewOf(themeId);
		if (!restore && !preview) return;
		const label = restore ? 'Original names' : `${preview.emoji} ${preview.name}`;
		const lines = restore
			? [`${theme.themed_channels} channel${theme.themed_channels === 1 ? '' : 's'} go back to their original names.`]
			: [
				`Up to ${preview.included} channel${preview.included === 1 ? '' : 's'} get ${label} names.`,
				theme.active
					? `Channels with ${theme.active.emoji} ${theme.active.name} names are renamed once, straight to the new name: the old emoji and separator come off and the new ones go on in the same edit.`
					: 'Each channel is renamed once.',
			];
		lines.push('Discord allows two renames per channel every 10 minutes, so this uses one of them.');
		const body = D.el('div', { className: 'theme-apply-confirm' }, lines.map((line) => D.el('p', { text: line })));
		const cm = modal();
		const confirmed = cm && typeof cm.confirm === 'function'
			? await cm.confirm('', { title: restore ? 'Switch back to the original names?' : `Apply ${label}?`, html: body, confirmText: 'Apply' })
			: window.confirm(lines.join('\n'));
		if (confirmed !== true) return;

		applying = true;
		refreshApplyButtons();
		const result = await D.fetchJson(`${apiUrl()}/apply`, {
			method: 'POST',
			headers: { 'Content-Type': 'application/json' },
			body: JSON.stringify({ theme: themeId }),
		});
		applying = false;
		if (!result.ok) {
			D.toast(result.error, 'error');
			refreshApplyButtons();
			return;
		}
		payload.theme.job = result.data.job;
		renderPanel();
		refreshApplyButtons();
		D.toast(`Switching to ${label}…`, 'info');
		schedulePoll();
	}

	function schedulePoll() {
		clearTimeout(pollTimer);
		const job = payload && payload.theme && payload.theme.job;
		if (job && job.state === 'running') pollTimer = setTimeout(poll, POLL_MS);
	}

	/** Follows a running switch; the form is rebuilt only when nothing is unsaved. */
	async function poll() {
		const result = await D.fetchJson(apiUrl());
		if (!result.ok || !result.data.theme) {
			pollTimer = setTimeout(poll, POLL_MS * 2);
			return;
		}
		const job = result.data.theme.job;
		const finished = !job || job.state !== 'running';
		if (finished && !isDirty()) {
			apply(result.data);
		} else {
			payload.theme = result.data.theme;
			renderPanel();
			refreshApplyButtons();
			schedulePoll();
		}
		if (finished && job) announceJob(job, isDirty());
	}

	function announceJob(job, dirty) {
		if (job.state === 'failed') {
			D.toast(`The switch to ${job.theme_name} failed: ${job.error || 'unknown error'}`, 'error');
			return;
		}
		const summary = job.summary || { renamed: 0, failures: [] };
		const failed = summary.failures.length;
		const message = `${job.theme_name}: ${summary.renamed} renamed${failed ? `, ${failed} failed` : ''}.`
			+ (dirty ? ' Save or discard your changes to see the new names.' : '');
		D.toast(message, failed ? 'warning' : 'success');
	}

	// ------------------------------------------------------ command panels

	const COMMAND_PANELS = {
		theme: themePanel,
	};

	/**
	 * Builds the command's panel. Hooks it may return: onDirtyChange(dirty),
	 * destroy().
	 */
	function renderPanel() {
		if (panelHooks && typeof panelHooks.destroy === 'function') panelHooks.destroy();
		const panel = document.getElementById('commandPanel');
		const build = COMMAND_PANELS[payload.command.name];
		panelHooks = null;
		if (!build) {
			panel.hidden = true;
			panel.replaceChildren();
			return;
		}
		panel.hidden = false;
		panelHooks = build(panel, payload, { isDirty }) || null;
	}

	/** /theme: the active theme, the switch limit, the latest switch, and a preview of every theme. */
	function themePanel(panel, data, context) {
		const theme = data.theme;
		if (!theme) {
			panel.hidden = true;
			return null;
		}

		const header = D.el('div', { className: 'dashboard-section-header' }, [
			D.el('h2', { className: 'dashboard-section-title' }, [D.icon('palette', 'dash-text-primary'), 'Channel theme']),
			theme.active
				? D.el('span', { className: 'dash-chip is-primary', text: `${theme.active.emoji} ${theme.active.name} is on` })
				: D.el('span', { className: 'dash-chip', text: 'Original names' }),
		]);

		const statusLines = [
			D.el('p', { className: 'theme-status-line' }, [
				D.icon('label'),
				`${theme.themed_channels} channel${theme.themed_channels === 1 ? ' has' : 's have'} a themed name.`,
			]),
		];
		if (theme.last_switch) {
			statusLines.push(D.el('p', { className: 'theme-status-line' }, [D.icon('history'), `Last switched ${D.relativeTime(theme.last_switch)}.`]));
		}
		statusLines.push(theme.next_switch_at
			? D.el('p', { className: 'theme-status-line is-warning' }, [
				D.icon('timer'),
				`Discord allows two renames per channel every 10 minutes. Next switch ${D.relativeTime(theme.next_switch_at)}.`,
			])
			: D.el('p', { className: 'theme-status-line is-ok' }, [D.icon('check_circle'), 'Ready to switch.']));
		if (!theme.bot_connected) {
			statusLines.push(D.el('p', { className: 'theme-status-line is-warning' }, [D.icon('cloud_off'), 'The bot is offline: switches cannot run until it is back.']));
		}

		const status = D.el('div', { className: 'theme-status' }, [
			D.el('div', { className: 'theme-status-emoji', attrs: { 'aria-hidden': 'true' }, text: theme.active ? theme.active.emoji : '↩️' }),
			D.el('div', { className: 'theme-status-body' }, [
				D.el('h3', { className: 'theme-status-title', text: theme.active ? `${theme.active.name} theme is on` : 'Channels have their original names' }),
				...statusLines,
			]),
		]);

		const howTo = D.el('div', { className: 'dash-notice' }, [
			D.icon('lightbulb'),
			D.el('p', {}, [
				'Pick a theme below and apply it here, or use ',
				D.el('code', { text: '/theme switch' }),
				' in Discord; ',
				D.el('strong', { text: 'Original names' }),
				' switches back. The settings below decide how names change.',
			]),
		]);

		const gallery = D.el('div', { className: 'theme-gallery', attrs: { role: 'radiogroup', 'aria-label': 'Theme to preview' } });
		const previewTitle = D.el('h3', { className: 'theme-preview-title' });
		const previewTable = D.el('div', { className: 'theme-preview-table' });
		const noteText = D.el('span', {});
		const showAllBtn = D.el('button', {
			className: 'theme-show-all',
			attrs: { type: 'button' },
			on: { click: () => showAllChanges(selectedTheme) },
		}, [D.icon('format_list_bulleted'), 'Show all changes']);
		const previewNote = D.el('p', { className: 'theme-preview-note' }, [noteText, showAllBtn]);
		const applyHolder = D.el('div', { className: 'theme-apply-holder' });

		function renderGallery() {
			gallery.replaceChildren(...theme.themes.map((item) => {
				const preview = previewOf(item.id);
				const isActive = theme.active && theme.active.id === item.id;
				const isPicked = item.id === selectedTheme;
				return D.el('button', {
					className: `theme-tile${isPicked ? ' is-picked' : ''}${isActive ? ' is-active' : ''}`,
					attrs: { type: 'button', role: 'radio', 'aria-checked': isPicked ? 'true' : 'false', title: item.description },
					on: { click: () => selectTheme(item.id) },
				}, [
					D.el('span', { className: 'theme-tile-emojis', text: item.emojis.slice(0, 5).join(' '), attrs: { 'aria-hidden': 'true' } }),
					D.el('span', { className: 'theme-tile-name', text: preview ? preview.name : item.name }),
					isActive ? D.el('span', { className: 'theme-tile-badge', text: 'On' }) : null,
				]);
			}));
		}

		function renderPreview() {
			const preview = previewOf(selectedTheme);
			previewTitle.replaceChildren(D.icon('visibility'), preview ? `Preview: ${preview.emoji} ${preview.name}` : 'Preview');
			if (!preview || preview.rows.length === 0) {
				previewTable.replaceChildren(D.el('p', { className: 'theme-preview-empty', text: 'No channel would be renamed with these settings.' }));
			} else {
				previewTable.replaceChildren(...preview.rows.map((row) => D.el('div', { className: 'theme-preview-row' }, [
					D.icon(D.CHANNEL_KIND_ICONS[row.kind] || 'tag', 'theme-preview-kind'),
					D.el('span', { className: 'theme-preview-before', text: row.before, title: row.before }),
					D.icon('arrow_forward', 'theme-preview-arrow'),
					D.el('span', { className: `theme-preview-after${row.before === row.after ? ' is-same' : ''}`, text: row.after, title: row.after }),
				])));
			}
			applyHolder.replaceChildren(...[applyActions(selectedTheme)].filter(Boolean));
			updateNote(context.isDirty());
			refreshApplyButtons();
		}

		function updateNote(dirty) {
			const preview = previewOf(selectedTheme);
			const included = preview ? preview.included : 0;
			const shown = Math.min(included, preview ? preview.rows.length : 0);
			const isActive = theme.active && theme.active.id === selectedTheme;
			showAllBtn.hidden = included === 0;
			noteText.textContent = dirty
				? 'You changed the settings: save them to update this preview.'
				: (isActive
					? `${preview.name} is on: the names channels had before it (what "Original names" brings back) and the names it gave. The first ${shown} of ${included}.`
					: `Previewing first ${shown} out of all ${included} channel${included === 1 ? '' : 's'} a switch would rename, with the saved settings.`);
			previewNote.classList.toggle('is-warning', dirty);
		}

		const onSelect = () => {
			renderGallery();
			renderPreview();
		};
		themeListeners.add(onSelect);

		renderGallery();
		renderPreview();
		panel.replaceChildren(...[
			header,
			status,
			jobStatus(theme.job),
			howTo,
			D.el('div', { className: 'theme-picker' }, [
				D.el('h3', { className: 'theme-picker-title', text: 'Themes' }),
				gallery,
			]),
			D.el('div', { className: 'theme-preview' }, [previewTitle, previewTable, previewNote, applyHolder]),
		].filter(Boolean));
		return {
			onDirtyChange: updateNote,
			destroy: () => themeListeners.delete(onSelect),
		};
	}

	/**
	 * Every channel a switch to `themeId` would rename (with the saved
	 * settings) in a dialog, with Copy and Export (channels_name_changes.txt).
	 */
	async function showAllChanges(themeId) {
		const result = await D.fetchJson(`${apiUrl()}/preview?theme=${encodeURIComponent(themeId)}`);
		if (!result.ok) {
			D.toast(result.error, 'error');
			return;
		}
		const { guild, active, preview } = result.data;
		const rows = preview.rows;
		const renamed = rows.filter((row) => row.before !== row.after).length;
		const label = `${preview.emoji} ${preview.name}`;
		const summary = active
			? `${preview.name} is on: the name each channel had before it (what "Original names" brings back) and the name it gave. ${rows.length} channel${rows.length === 1 ? '' : 's'}.`
			: `${renamed} of ${rows.length} channel${rows.length === 1 ? '' : 's'} get a new name with the saved settings${isDirty() ? ' (your unsaved changes are not in this list)' : ''}.`;
		const text = changesText({ guild, active, label, rows, renamed });

		// Enter would close the dialog (CustomModal's key handler), so these
		// buttons keep their own Enter.
		const keepEnter = (event) => {
			if (event.key === 'Enter') event.stopPropagation();
		};
		const body = D.el('div', { className: 'theme-changes' }, [
			D.el('p', { className: 'theme-changes-summary', text: summary }),
			D.el('div', { className: 'theme-changes-tools' }, [
				D.el('button', {
					className: 'btn btn-secondary cc-small-btn',
					attrs: { type: 'button' },
					on: { click: () => D.copyText(text, 'Changes'), keydown: keepEnter },
				}, [D.icon('content_copy'), 'Copy to clipboard']),
				D.el('button', {
					className: 'btn btn-secondary cc-small-btn',
					attrs: { type: 'button' },
					on: {
						click: () => {
							downloadText(CHANGES_FILE_NAME, text);
							D.toast(`Saved ${CHANGES_FILE_NAME}.`, 'success');
						},
						keydown: keepEnter,
					},
				}, [D.icon('download'), `Export ${CHANGES_FILE_NAME}`]),
			]),
			rows.length
				? D.el('div', { className: 'theme-preview-table theme-changes-list' }, rows.map((row) => D.el('div', { className: 'theme-preview-row' }, [
					D.icon(D.CHANNEL_KIND_ICONS[row.kind] || 'tag', 'theme-preview-kind'),
					D.el('span', { className: 'theme-preview-before', text: row.before, title: row.before }),
					D.icon('arrow_forward', 'theme-preview-arrow'),
					D.el('span', { className: `theme-preview-after${row.before === row.after ? ' is-same' : ''}`, text: row.after, title: row.after }),
				])))
				: D.el('p', { className: 'theme-preview-empty', text: 'No channel would be renamed with these settings.' }),
		]);
		const cm = modal();
		if (cm && typeof cm.show === 'function') {
			cm.show({ title: `All changes: ${label}`, html: body, type: 'info', icon: 'format_list_bulleted', confirmText: 'Close', width: '760px' });
		} else {
			window.alert(text);
		}
	}

	const CHANGES_FILE_NAME = 'channels_name_changes.txt';

	/** The changes as text: a short header, then "old name → new name" per channel. */
	function changesText({ guild, active, label, rows, renamed }) {
		const lines = [
			`/theme ${active ? 'names' : 'changes'}: ${label}`,
			`Server: ${guild.name} (${guild.id})`,
			`Made: ${new Date().toLocaleString()}, with the saved settings`,
			active
				? `This theme is on: original name → name it gave (${rows.length} channels)`
				: `${rows.length} channels, ${renamed} renamed`,
			'',
			active ? 'original name → themed name' : 'old name → new name',
			...rows.map((row) => `${row.before} → ${row.after}${row.before === row.after ? ' (no change)' : ''}`),
		];
		return `${lines.join('\n')}\n`;
	}

	function downloadText(fileName, text) {
		// The byte order mark helps older Windows editors read the emoji.
		const blob = new Blob(['\uFEFF', text], { type: 'text/plain;charset=utf-8' });
		const url = URL.createObjectURL(blob);
		const link = D.el('a', { href: url, attrs: { download: fileName }, hidden: true });
		document.body.appendChild(link);
		link.click();
		link.remove();
		setTimeout(() => URL.revokeObjectURL(url), 1000);
	}

	/** The latest switch: progress while it runs, then what it did (for an hour). */
	function jobStatus(job) {
		if (!job) return null;
		const recent = job.state === 'running' || (job.finished_at && Date.now() / 1000 - job.finished_at < 3600);
		if (!recent) return null;
		const from = job.source === 'dashboard' ? 'from the dashboard' : 'from Discord';
		if (job.state === 'running') {
			const percent = job.total ? Math.round((job.done / job.total) * 100) : 0;
			const bar = D.el('div', {
				className: 'theme-job-bar',
				attrs: { role: 'progressbar', 'aria-valuemin': '0', 'aria-valuemax': String(job.total || 0), 'aria-valuenow': String(job.done) },
			}, [D.el('span', { className: 'theme-job-bar-fill' })]);
			bar.firstChild.style.width = `${percent}%`;
			return D.el('div', { className: 'theme-job is-running', attrs: { 'aria-live': 'polite' } }, [
				D.el('p', { className: 'theme-job-title' }, [
					D.icon('sync', 'theme-job-spin'),
					`Switching to ${job.theme_name} (${from})… ${job.done} of ${job.total} channels`,
				]),
				bar,
			]);
		}
		if (job.state === 'failed') {
			return D.el('div', { className: 'theme-job is-failed' }, [
				D.el('p', { className: 'theme-job-title' }, [D.icon('error'), `The switch to ${job.theme_name} failed ${D.relativeTime(job.finished_at)}: ${job.error || 'unknown error'}`]),
			]);
		}
		const summary = job.summary || { renamed: 0, failures: [], unchanged: 0, kept: 0, skipped: 0 };
		const parts = [`${summary.renamed} renamed`];
		if (summary.unchanged) parts.push(`${summary.unchanged} already right`);
		if (summary.kept) parts.push(`${summary.kept} kept (renamed by someone)`);
		if (summary.failures.length) parts.push(`${summary.failures.length} failed`);
		const box = D.el('div', { className: `theme-job ${summary.failures.length ? 'is-failed' : 'is-done'}` }, [
			D.el('p', { className: 'theme-job-title' }, [
				D.icon(summary.failures.length ? 'warning' : 'task_alt'),
				`Switched to ${job.theme_name} ${D.relativeTime(job.finished_at)} (${from}): ${parts.join(', ')}.`,
			]),
		]);
		if (summary.failures.length) {
			box.appendChild(D.el('ul', { className: 'theme-job-failures' }, summary.failures.slice(0, 10).map((line) => D.el('li', { text: line }))));
		}
		return box;
	}

	// ---------------------------------------------------- setting editors

	/**
	 * Editors for `custom` settings: (container, value, context) ->
	 * { get(), extras?(), problem?(), destroy?() }. `get` returns the
	 * value in the server's stored form, so an unchanged editor is not
	 * "dirty". `context.changed()` after every edit.
	 */
	const SETTING_EDITORS = {
		theme_custom: themeCustomEditor,
	};

	// Emoji detection, the same as channel_theme::split_leading_emoji.
	const PICTOGRAPHIC_RANGES = [
		[0x00A9, 0x00A9], [0x00AE, 0x00AE], [0x203C, 0x203C], [0x2049, 0x2049], [0x2122, 0x2122],
		[0x2139, 0x2139], [0x2194, 0x2199], [0x21A9, 0x21AA], [0x231A, 0x231B], [0x2328, 0x2328],
		[0x23CF, 0x23CF], [0x23E9, 0x23F3], [0x23F8, 0x23FA], [0x24C2, 0x24C2], [0x25AA, 0x25AB],
		[0x25B6, 0x25B6], [0x25C0, 0x25C0], [0x25FB, 0x25FE], [0x2600, 0x27BF], [0x2934, 0x2935],
		[0x2B05, 0x2B07], [0x2B1B, 0x2B1C], [0x2B50, 0x2B50], [0x2B55, 0x2B55], [0x3030, 0x3030],
		[0x303D, 0x303D], [0x3297, 0x3297], [0x3299, 0x3299], [0x1F000, 0x1F1E5], [0x1F200, 0x1FAFF],
	];
	const SEPARATOR_CHARS = new Set(['・', '┃', '｜', '|', '丨', '│', '︱', '╏', '-', '—', '_', ':', '·', '•', '»', '>', '~', '.', ' ']);
	const MAX_NAME_CHARS = 100;

	const OPEN_GROUPS_KEY = 'botDashboard.emojiPickerGroups';
	const DEFAULT_OPEN_GROUPS = ['lib:channels', ...['christmas', 'new_year', 'lunar_new_year', 'valentine', 'easter', 'pride', 'summer', 'autumn', 'halloween', 'birthday'].map((id) => `theme:${id}`)];

	/** sessionStorage, kept for the browser tab; null when unavailable. */
	function sessionGet(key) {
		try {
			return JSON.parse(window.sessionStorage.getItem(key));
		} catch (_) {
			return null;
		}
	}

	function sessionSet(key, value) {
		try {
			window.sessionStorage.setItem(key, JSON.stringify(value));
		} catch (_) {
			// Private mode or storage full: forget it.
		}
	}

	function inRanges(code) {
		return PICTOGRAPHIC_RANGES.some(([low, high]) => code >= low && code <= high);
	}

	/** "💬・general" -> ["💬", "・general"]. */
	function splitLeadingEmoji(name) {
		const chars = Array.from(name);
		let end = 0;
		let length = 0;
		for (let i = 0; i < chars.length; i += 1) {
			const code = chars[i].codePointAt(0);
			const next = chars[i + 1];
			let accepted;
			if (inRanges(code) || (code >= 0x1F1E6 && code <= 0x1F1FF)) {
				accepted = true;
			} else if (code === 0x200D || code === 0xFE0E || code === 0xFE0F || code === 0x20E3 || (code >= 0x1F3FB && code <= 0x1F3FF) || (code >= 0xE0020 && code <= 0xE007F)) {
				accepted = end > 0;
			} else {
				accepted = /[0-9#*]/.test(chars[i]) && (next === '️' || next === '⃣');
			}
			if (!accepted) break;
			end = i + 1;
			length += chars[i].length;
		}
		return [name.slice(0, length), name.slice(length)];
	}

	function stripDecoration(name) {
		const [lead, rest] = splitLeadingEmoji(name);
		if (!lead) return name;
		let i = 0;
		const chars = Array.from(rest);
		while (i < chars.length && SEPARATOR_CHARS.has(chars[i])) i += 1;
		return chars.slice(i).join('');
	}

	function separatorIn(name) {
		const [lead, rest] = splitLeadingEmoji(name);
		if (!lead) return '';
		const stripped = stripDecoration(name);
		return rest.slice(0, rest.length - stripped.length);
	}

	function isSingleEmoji(text) {
		return text.length > 0 && Array.from(text).length <= 16 && splitLeadingEmoji(text)[1] === '';
	}

	/** Every emoji in a pasted text: "🎄 🎅x❄️" -> ["🎄", "🎅", "❄️"]. */
	function emojisIn(text) {
		const found = [];
		let rest = text;
		while (rest.length) {
			const [lead, after] = splitLeadingEmoji(rest);
			if (lead) {
				found.push(lead);
				rest = after;
			} else {
				rest = Array.from(rest).slice(1).join('');
			}
		}
		return found;
	}

	const TEXT_STYLE_KINDS = new Set(['text', 'announcement', 'forum', 'media']);
	const VOICE_KINDS = new Set(['voice', 'stage']);

	/** A name as Discord stores it (channel_theme::finish_name). */
	function finishName(name, kind) {
		const styled = TEXT_STYLE_KINDS.has(kind) ? name.toLowerCase().replace(/ /g, '-') : name;
		return Array.from(styled).slice(0, MAX_NAME_CHARS).join('');
	}

	function themeCustomEditor(container, value, context) {
		const theme = payload.theme;
		if (!theme) {
			container.appendChild(D.el('span', { className: 'dash-chip', text: 'Not available' }));
			return { get: () => value };
		}
		const limits = theme.limits;
		const themesById = Object.fromEntries(theme.themes.map((item) => [item.id, item]));
		const knownChannels = new Set(theme.channels.map((channel) => channel.id));
		const channelsById = Object.fromEntries(theme.channels.map((channel) => [channel.id, channel]));
		const activeId = theme.active ? theme.active.id : null;
		/** theme id -> its Custom settings, as edited. */
		const state = clone(value && typeof value === 'object' && !Array.isArray(value) ? value : {});
		/** channel id -> { emoji, name }: edited names to go back to (active theme only). */
		const originals = {};
		const cleanups = [];
		let filterText = '';
		let channelRows = [];
		const collapsedKey = `botDashboard.collapsedCategories.${guildId}`;
		const storedCollapsed = sessionGet(collapsedKey);
		/** Category ids whose channels are hidden in the list (kept for the tab). */
		const collapsed = new Set(Array.isArray(storedCollapsed) ? storedCollapsed : []);

		const root = D.el('div', { className: 'cc-editor', attrs: { role: 'group', 'aria-labelledby': context.labelId } });
		container.appendChild(root);

		// --- state helpers

		function entry(id) {
			if (!state[id]) state[id] = {};
			return state[id];
		}

		function presetOf(id) {
			const custom = state[id];
			if (custom && Array.isArray(custom.emojis)) return custom.emojis;
			return themesById[id].emojis.map((emoji) => ({ emoji, enabled: true }));
		}

		function ownPreset(id) {
			const custom = entry(id);
			if (!Array.isArray(custom.emojis)) custom.emojis = presetOf(id).map((item) => ({ ...item }));
			return custom.emojis;
		}

		function enabledEmojis(id) {
			return presetOf(id).filter((item) => item.enabled !== false).map((item) => item.emoji);
		}

		function separatorOf(id) {
			const custom = state[id];
			return custom && typeof custom.separator === 'string' ? custom.separator : limits.default_separator;
		}

		function choiceOf(id, channelId) {
			const custom = state[id];
			return (custom && custom.channels && custom.channels[channelId]) || null;
		}

		function setChoice(id, channelId, patch) {
			const custom = entry(id);
			custom.channels = custom.channels || {};
			custom.channels[channelId] = { enabled: true, random: false, ...(custom.channels[channelId] || {}), ...patch };
		}

		function displayName(id) {
			const custom = state[id];
			const name = custom && typeof custom.name === 'string' ? custom.name.trim() : '';
			return name || themesById[id].name;
		}

		/** The name a channel goes back to, with edits. */
		function baseOf(channel) {
			const edit = originals[channel.id];
			return edit ? composeOriginal(channel, edit) : channel.base;
		}

		function composeOriginal(channel, edit) {
			const emoji = edit.emoji.trim();
			const name = edit.name.trim();
			if (!emoji) return finishName(name, channel.kind);
			const separator = channel.base_emoji ? channel.base_separator : limits.default_separator;
			return finishName(`${emoji}${separator}${name}`, channel.kind);
		}

		function isLocked(id) {
			return id === activeId;
		}

		/** Every channel's new name under theme `id`, as the server works it out. */
		function computeNames(id) {
			const emojis = enabledEmojis(id);
			const disabled = new Set(presetOf(id).filter((item) => item.enabled === false).map((item) => item.emoji));
			const custom = state[id] || {};
			const separator = separatorOf(id);
			const out = {};
			let index = 0;
			for (const channel of theme.channels) {
				const choice = choiceOf(id, channel.id);
				let kindIncluded = true;
				if (channel.kind === 'category') kindIncluded = custom.include_categories !== false;
				else if (VOICE_KINDS.has(channel.kind)) kindIncluded = custom.include_voice !== false;
				else if (channel.kind === 'other') kindIncluded = false;
				const included = emojis.length > 0 && kindIncluded && (!choice || choice.enabled !== false);
				if (!included) {
					out[channel.id] = { included: false };
					continue;
				}
				const auto = emojis[index % emojis.length];
				index += 1;
				// A pick is kept unless it is one of this theme's emojis that is
				// off; "" is "no emoji".
				let emoji = auto;
				let mode = 'auto';
				if (choice && typeof choice.emoji === 'string' && !disabled.has(choice.emoji)) {
					emoji = choice.emoji;
					mode = emoji === '' ? 'none' : 'picked';
				}
				const ownName = choice && typeof choice.name === 'string' ? choice.name.trim() : '';
				const base = baseOf(channel);
				const name = ownName || stripDecoration(base);
				let full;
				if (!emoji) full = name || base;
				else if (!name) full = emoji;
				else full = `${emoji}${separator}${name}`;
				out[channel.id] = { included: true, emoji, mode, name, full: finishName(full, channel.kind) };
			}
			return out;
		}

		// --- value for the form (the server's stored form)

		function canonical() {
			const out = {};
			for (const [id, custom] of Object.entries(state)) {
				const own = themesById[id];
				if (!own || !custom) continue;
				const clean = {};
				const name = typeof custom.name === 'string' ? custom.name.trim() : '';
				if (name && name !== own.name) clean.name = name;
				if (Array.isArray(custom.emojis)) {
					const builtIn = custom.emojis.length === own.emojis.length
						&& custom.emojis.every((item, i) => item.enabled !== false && item.emoji === own.emojis[i]);
					if (!builtIn) clean.emojis = custom.emojis.map((item) => ({ emoji: item.emoji, enabled: item.enabled !== false }));
				}
				if (typeof custom.separator === 'string' && custom.separator !== limits.default_separator) clean.separator = custom.separator;
				if (custom.include_categories === false) clean.include_categories = false;
				if (custom.include_voice === false) clean.include_voice = false;
				const channels = {};
				for (const [channelId, choice] of Object.entries(custom.channels || {})) {
					if (!knownChannels.has(channelId) || !choice) continue;
					const item = { enabled: choice.enabled !== false, random: choice.random === true };
					if (typeof choice.emoji === 'string') item.emoji = choice.emoji;
					const channelName = typeof choice.name === 'string' ? choice.name.trim() : '';
					if (channelName) item.name = channelName;
					if (!item.enabled || item.random || item.emoji !== undefined || item.name) channels[channelId] = item;
				}
				if (Object.keys(channels).length) clean.channels = channels;
				if (Object.keys(clean).length) out[id] = clean;
			}
			return out;
		}

		function extras() {
			const edits = {};
			for (const [channelId, edit] of Object.entries(originals)) {
				const channel = channelsById[channelId];
				if (!channel) continue;
				const full = composeOriginal(channel, edit);
				if (full !== channel.base) edits[channelId] = full;
			}
			return Object.keys(edits).length ? { theme_originals: edits } : {};
		}

		function problem() {
			for (const [channelId, edit] of Object.entries(originals)) {
				const channel = channelsById[channelId];
				if (!channel) continue;
				if (!composeOriginal(channel, edit)) return `${channel.live} needs a name to go back to.`;
			}
			return null;
		}

		function changed() {
			refreshChannels();
			refreshPicker();
			context.changed();
		}

		// --- layout

		const picker = D.el('div', { className: 'cc-theme-picker', attrs: { role: 'radiogroup', 'aria-label': 'Theme to customize' } });
		const body = D.el('div', { className: 'cc-body' });
		root.append(picker, body);

		function refreshPicker() {
			const edited = canonical();
			picker.replaceChildren(...theme.themes.map((item) => {
				const picked = item.id === selectedTheme;
				const enabled = enabledEmojis(item.id);
				return D.el('button', {
					className: `cc-theme-chip${picked ? ' is-picked' : ''}`,
					attrs: { type: 'button', role: 'radio', 'aria-checked': picked ? 'true' : 'false', title: item.description },
					on: { click: () => selectTheme(item.id) },
				}, [
					D.el('span', { className: 'cc-theme-chip-emoji', text: enabled[0] || '∅', attrs: { 'aria-hidden': 'true' } }),
					D.el('span', { text: displayName(item.id) }),
					item.id === activeId ? D.el('span', { className: 'cc-theme-chip-badge', text: 'On' }) : null,
					edited[item.id] ? D.el('span', { className: 'cc-theme-chip-dot', title: 'Customized', attrs: { 'aria-label': 'Customized' } }) : null,
				]);
			}));
		}

		function renderBody() {
			for (const cleanup of cleanups.splice(0)) cleanup();
			closeEmojiPopover();
			const id = selectedTheme;
			if (!themesById[id]) {
				body.replaceChildren();
				return;
			}
			const locked = isLocked(id);
			const parts = [];
			if (locked) {
				parts.push(D.el('div', { className: 'dash-notice cc-lock-notice' }, [
					D.icon('lock'),
					D.el('p', {}, [
						D.el('strong', { text: `${displayName(id)} is on. ` }),
						'The new names it gave channels are locked. You can change the names they go back to (the "Now" column). To change the new names, switch to another theme or back to the original names first.',
					]),
				]));
			}
			parts.push(themeFields(id), presetSection(id), channelSection(id));
			body.replaceChildren(...parts);
			refreshChannels();
		}

		// --- theme fields: name, separator, kinds

		function field(label, control, hint) {
			if (control.tagName === 'INPUT') control.setAttribute('aria-label', label);
			const input = control.querySelector && control.querySelector('input');
			if (input) input.setAttribute('aria-label', label);
			return D.el('div', { className: 'cc-field' }, [
				D.el('span', { className: 'cc-field-label', text: label }),
				control,
				hint ? D.el('span', { className: 'cc-field-hint', text: hint }) : null,
			]);
		}

		function themeFields(id) {
			const own = themesById[id];
			const nameInput = D.el('input', {
				className: 'form-input cc-input',
				attrs: { type: 'text', maxlength: limits.theme_name_chars, placeholder: own.name, autocomplete: 'off' },
				on: {
					input: () => {
						entry(id).name = nameInput.value;
						changed();
					},
				},
			});
			nameInput.value = state[id] && state[id].name ? state[id].name : '';

			const separatorInput = D.el('input', {
				className: 'form-input cc-input cc-separator-input',
				attrs: { type: 'text', maxlength: limits.separator_chars, autocomplete: 'off', placeholder: 'none' },
				on: {
					input: () => {
						entry(id).separator = separatorInput.value;
						markSeparator();
						changed();
					},
				},
			});
			separatorInput.value = separatorOf(id);
			const quick = ['・', '┃', '｜', '-', '»', ''].map((separator) => D.el('button', {
				className: 'cc-mini-chip',
				attrs: { type: 'button' },
				dataset: { separator },
				text: separator === '' ? 'None' : separator,
				on: {
					click: () => {
						separatorInput.value = separator;
						entry(id).separator = separator;
						markSeparator();
						changed();
					},
				},
			}));
			function markSeparator() {
				for (const chip of quick) chip.classList.toggle('is-picked', chip.dataset.separator === separatorInput.value);
			}
			markSeparator();

			const categoriesHolder = D.el('div', { className: 'cc-switch-holder' });
			const voiceHolder = D.el('div', { className: 'cc-switch-holder' });
			const grid = D.el('div', { className: 'cc-fields' }, [
				field('Theme name', nameInput, `Shown on the dashboard and in Discord. Empty: ${own.name}.`),
				field('Separator', D.el('div', { className: 'cc-separator' }, [separatorInput, D.el('div', { className: 'cc-mini-chips' }, quick)]),
					'Between the emoji and the name.'),
				field('Theme categories', categoriesHolder),
				field('Theme voice and stage channels', voiceHolder),
			]);
			const categories = switchControl(categoriesHolder, null, [{ label: 'Off', value: false }, { label: 'On', value: true }],
				!(state[id] && state[id].include_categories === false), (next) => {
					entry(id).include_categories = next;
					changed();
				});
			const voice = switchControl(voiceHolder, null, [{ label: 'Off', value: false }, { label: 'On', value: true }],
				!(state[id] && state[id].include_voice === false), (next) => {
					entry(id).include_voice = next;
					changed();
				});
			void categories;
			void voice;
			labelSwitch(categoriesHolder, 'Theme categories');
			labelSwitch(voiceHolder, 'Theme voice and stage channels');
			return D.el('div', { className: 'cc-section' }, [
				D.el('h4', { className: 'cc-section-title' }, [D.icon('badge'), 'Theme']),
				grid,
			]);
		}

		// --- emoji preset

		function presetSection(id) {
			const section = D.el('div', { className: 'cc-section' });
			const chips = D.el('div', { className: 'cc-preset', attrs: { role: 'list' } });
			const count = D.el('span', { className: 'cc-count' });
			const warning = D.el('p', { className: 'cc-warning', hidden: true });
			const addInput = D.el('input', {
				className: 'form-input cc-input cc-emoji-input',
				attrs: { type: 'text', placeholder: 'Paste or type emoji', autocomplete: 'off', 'aria-label': 'Emoji to add' },
				on: {
					keydown: (event) => {
						if (event.key === 'Enter') {
							event.preventDefault();
							addEmojis();
						}
					},
				},
			});
			const addBtn = D.el('button', { className: 'btn btn-secondary cc-small-btn', attrs: { type: 'button' }, on: { click: addEmojis } }, [D.icon('add'), 'Add']);
			const restoreBtn = D.el('button', {
				className: 'btn btn-secondary cc-small-btn',
				attrs: { type: 'button' },
				on: {
					click: () => {
						if (state[id]) delete state[id].emojis;
						renderChips();
						changed();
					},
				},
			}, [D.icon('restart_alt'), 'Built-in emojis']);

			function addEmojis() {
				const found = emojisIn(addInput.value.trim());
				if (found.length === 0) {
					D.toast('Type or paste an emoji to add.', 'warning');
					return;
				}
				const preset = ownPreset(id);
				let added = 0;
				for (const emoji of found) {
					if (preset.length >= limits.preset_emojis) {
						D.toast(`A preset holds at most ${limits.preset_emojis} emojis.`, 'warning');
						break;
					}
					if (preset.some((item) => item.emoji === emoji)) continue;
					preset.push({ emoji, enabled: true });
					added += 1;
				}
				addInput.value = '';
				if (added === 0 && found.length) D.toast('Those emojis are already in the preset.', 'info');
				renderChips();
				changed();
			}

			function renderChips() {
				const preset = presetOf(id);
				chips.replaceChildren(...preset.map((item, index) => {
					const on = item.enabled !== false;
					return D.el('div', { className: `cc-preset-chip${on ? '' : ' is-off'}`, attrs: { role: 'listitem' } }, [
						D.el('button', {
							className: 'cc-preset-toggle',
							attrs: { type: 'button', 'aria-pressed': on ? 'true' : 'false', title: on ? 'On: click to stop using it' : 'Off: click to use it' },
							text: item.emoji,
							on: {
								click: () => {
									ownPreset(id)[index].enabled = !on;
									renderChips();
									changed();
								},
							},
						}),
						D.el('button', {
							className: 'cc-preset-remove',
							attrs: { type: 'button', 'aria-label': `Remove ${item.emoji}`, title: 'Remove' },
							on: {
								click: () => {
									const own = ownPreset(id);
									if (own.length <= 1) {
										D.toast('Keep at least one emoji in the preset.', 'warning');
										return;
									}
									own.splice(index, 1);
									renderChips();
									changed();
								},
							},
						}, [D.icon('close')]),
					]);
				}));
				const enabled = preset.filter((item) => item.enabled !== false).length;
				count.textContent = `${enabled} on · ${preset.length}/${limits.preset_emojis}`;
				warning.hidden = enabled > 0;
				warning.textContent = 'Every emoji is off, so this theme renames no channel.';
				restoreBtn.hidden = !(state[id] && Array.isArray(state[id].emojis));
				addInput.disabled = preset.length >= limits.preset_emojis;
				addBtn.disabled = addInput.disabled;
			}

			renderChips();
			section.append(
				D.el('div', { className: 'cc-section-head' }, [
					D.el('h4', { className: 'cc-section-title' }, [D.icon('mood'), 'Emoji preset']),
					count,
				]),
				D.el('p', { className: 'cc-section-desc', text: 'Channels get these emojis in turn. Click an emoji to turn it off or on; off emojis are never used.' }),
				chips,
				warning,
				D.el('div', { className: 'cc-preset-add' }, [addInput, addBtn, restoreBtn]),
			);
			return section;
		}

		// --- channel list

		function channelSection(id) {
			const locked = isLocked(id);
			const filterInput = D.el('input', {
				className: 'form-input cc-input cc-filter',
				attrs: { type: 'search', placeholder: 'Filter channels', 'aria-label': 'Filter channels', autocomplete: 'off' },
				on: {
					input: () => {
						filterText = filterInput.value.trim().toLowerCase();
						refreshChannels();
					},
				},
			});
			filterInput.value = filterText;
			const diceBtn = D.el('button', {
				className: 'btn btn-secondary cc-small-btn',
				attrs: { type: 'button', title: 'Pick a random emoji from the preset for every channel with 🎲 on' },
				on: { click: () => rollDice(id) },
				hidden: locked,
			}, [D.icon('casino'), 'Roll dice']);
			const counts = D.el('span', { className: 'cc-count', attrs: { 'data-channel-count': '' } });

			const head = D.el('div', { className: 'cc-channel-row cc-channel-head', attrs: { 'aria-hidden': 'true' } }, [
				D.el('span', {}),
				D.el('span', { text: locked ? 'Goes back to' : 'Now' }),
				D.el('span', {}),
				D.el('span', { text: locked ? 'Now (locked)' : 'New name' }),
				D.el('span', { text: 'Apply' }),
				D.el('span', { text: 'Emoji' }),
			]);
			const list = D.el('div', { className: 'cc-channel-list' });
			channelRows = theme.channels.map((channel) => channelRow(id, channel, locked));
			list.append(head, ...channelRows.map((row) => row.element));
			if (theme.channels.length === 0) {
				list.appendChild(D.el('p', { className: 'theme-preview-empty', text: 'The bot cannot see any channel in this server.' }));
			}

			const actions = applyActions(id, { quick: true });
			return D.el('div', { className: 'cc-section cc-channels' }, [
				D.el('div', { className: 'cc-section-head' }, [
					D.el('h4', { className: 'cc-section-title' }, [D.icon('list'), 'Channels']),
					counts,
				]),
				D.el('p', {
					className: 'cc-section-desc',
					text: locked
						? 'While this theme is on, edit the emoji and name each channel goes back to.'
						: 'Pick each channel\'s emoji (from this preset, another theme, or none) and edit its name. Turn a channel off to leave it alone, or turn on 🎲 and roll the dice for random emojis. Click a category\'s arrow to hide or show its channels.',
				}),
				D.el('div', { className: 'cc-channel-tools' }, [filterInput, diceBtn]),
				list,
				actions ? D.el('div', { className: 'cc-apply' }, [
					D.el('p', {
						className: 'cc-section-desc',
						text: activeId && !locked
							? `Quick-apply renames each channel once: its ${theme.active.emoji} emoji and separator come off and this theme's emoji, name, and separator go on in the same edit. Save your changes first.`
							: 'Applying uses the saved settings, so save your changes first.',
					}),
					actions,
				]) : null,
			]);
		}

		function channelRow(id, channel, locked) {
			let kindIcon = D.icon(D.CHANNEL_KIND_ICONS[channel.kind] || 'tag', 'cc-kind');
			if (channel.kind === 'category') {
				kindIcon = D.el('button', {
					className: 'cc-collapse',
					attrs: { type: 'button', 'aria-expanded': collapsed.has(channel.id) ? 'false' : 'true', title: 'Show or hide its channels', 'aria-label': `Show or hide the channels in ${channel.live}` },
					on: { click: () => toggleCategory(channel.id) },
				}, [D.icon('expand_more')]);
			}
			const element = D.el('div', {
				className: `cc-channel-row${channel.kind === 'category' ? ' is-category' : ''}${channel.parent_id ? ' is-child' : ''}`,
				dataset: { channel: channel.id },
			});
			const row = { channel, element, collapseBtn: channel.kind === 'category' ? kindIcon : null };

			// "Now" (or, while locked, "Goes back to")
			let current;
			if (locked && channel.themed) {
				const edit = originals[channel.id] || { emoji: channel.base_emoji, name: stripDecoration(channel.base) };
				let backEmoji = edit.emoji;
				const emojiBtn = D.el('button', {
					className: 'cc-emoji-box cc-emoji-btn',
					attrs: { type: 'button', 'aria-haspopup': 'true', 'aria-label': `Emoji ${channel.live} goes back to`, title: 'Pick any emoji, or none' },
					on: {
						click: (event) => openLibraryPopover(event.currentTarget, backEmoji, (emoji) => {
							backEmoji = emoji;
							showBackEmoji();
							onEdit();
						}),
					},
				});
				const showBackEmoji = () => {
					emojiBtn.textContent = backEmoji || '∅';
					emojiBtn.classList.toggle('is-none', !backEmoji);
				};
				showBackEmoji();
				const nameInput = D.el('input', {
					className: 'form-input cc-input',
					attrs: { type: 'text', maxlength: MAX_NAME_CHARS, 'aria-label': `Name ${channel.live} goes back to`, autocomplete: 'off' },
				});
				nameInput.value = edit.name;
				const onEdit = () => {
					const next = { emoji: backEmoji, name: nameInput.value };
					if (composeOriginal(channel, next) === channel.base) delete originals[channel.id];
					else originals[channel.id] = next;
					nameInput.classList.toggle('is-invalid', composeOriginal(channel, next) === '');
					context.changed();
				};
				nameInput.addEventListener('input', onEdit);
				current = D.el('div', { className: 'cc-name-edit' }, [emojiBtn, nameInput]);
			} else {
				const name = channel.live;
				const [lead] = splitLeadingEmoji(name);
				current = D.el('div', { className: 'cc-name-static', title: name }, [
					D.el('span', { className: 'cc-emoji-box is-static', text: lead || '–' }),
					D.el('span', { className: 'cc-name-text', text: lead ? stripDecoration(name) : name }),
				]);
				if (activeId === null) current.title = `${name} (switch a theme on to edit the name it goes back to)`;
			}

			// New name
			let next;
			if (locked) {
				const [lead] = splitLeadingEmoji(channel.live);
				next = channel.themed
					? D.el('div', { className: 'cc-name-static is-locked', title: channel.live }, [
						D.el('span', { className: 'cc-emoji-box is-static', text: lead || '–' }),
						D.el('span', { className: 'cc-name-text', text: lead ? stripDecoration(channel.live) : channel.live }),
						D.icon('lock', 'cc-lock'),
					])
					: D.el('div', { className: 'cc-name-static is-muted', text: 'Keeps its name' });
			} else {
				const choice = choiceOf(id, channel.id);
				row.emojiBtn = D.el('button', {
					className: 'cc-emoji-box cc-emoji-btn',
					attrs: { type: 'button', 'aria-haspopup': 'true', 'aria-label': `Emoji for ${channel.live}` },
					on: { click: (event) => openEmojiPopover(event.currentTarget, id, channel) },
				});
				row.nameInput = D.el('input', {
					className: 'form-input cc-input',
					attrs: { type: 'text', maxlength: limits.channel_name_chars, 'aria-label': `New name for ${channel.live}`, autocomplete: 'off' },
					on: {
						input: () => {
							// The channel's own name (prefilled) is not stored, so it
							// keeps following the name the channel goes back to.
							const value = row.nameInput.value;
							const own = stripDecoration(baseOf(channel));
							setChoice(id, channel.id, { name: value.trim() === own ? null : value });
							changed();
						},
					},
				});
				row.nameInput.value = choice && choice.name ? choice.name : stripDecoration(baseOf(channel));
				row.result = D.el('span', { className: 'cc-result' });
				next = D.el('div', { className: 'cc-name-new' }, [
					D.el('div', { className: 'cc-name-edit' }, [row.emojiBtn, row.nameInput]),
					row.result,
				]);
			}

			// Apply (on/off) and emoji (pick/dice)
			const applyHolder = D.el('div', { className: 'cc-switch-holder' });
			const randomHolder = D.el('div', { className: 'cc-switch-holder' });
			const choice = choiceOf(id, channel.id);
			row.applySwitch = switchControl(applyHolder, null, [{ label: 'Off', value: false }, { label: 'On', value: true }],
				!(choice && choice.enabled === false), (on) => {
					setChoice(id, channel.id, { enabled: on });
					changed();
				});
			row.randomSwitch = switchControl(randomHolder, null, [{ label: 'Pick', value: false }, { label: '🎲', value: true }],
				Boolean(choice && choice.random), (random) => {
					setChoice(id, channel.id, { random });
					if (random) rollOne(id, channel);
					changed();
				});
			labelSwitch(applyHolder, `Apply the theme to ${channel.live}`);
			labelSwitch(randomHolder, `Random emoji for ${channel.live}`);
			if (locked) row.randomSwitch.setDisabled(true);
			row.applyHolder = applyHolder;
			row.randomHolder = randomHolder;

			element.append(
				kindIcon,
				current,
				D.icon('arrow_forward', 'cc-arrow'),
				next,
				applyHolder,
				randomHolder,
			);
			return row;
		}

		function labelSwitch(holder, label) {
			const element = holder.querySelector('.custom-switch');
			if (element) element.setAttribute('aria-label', label);
		}

		function refreshChannels() {
			const id = selectedTheme;
			if (!themesById[id]) return;
			const names = computeNames(id);
			const locked = isLocked(id);
			const custom = state[id] || {};
			let included = 0;
			let shown = 0;
			for (const row of channelRows) {
				const { channel } = row;
				const computed = names[channel.id] || { included: false };
				if (computed.included) included += 1;
				const choice = choiceOf(id, channel.id);
				const random = Boolean(choice && choice.random);
				// Kinds the theme leaves alone have no switches.
				let kindOff = null;
				if (channel.kind === 'category' && custom.include_categories === false) kindOff = 'Categories are not themed';
				if (VOICE_KINDS.has(channel.kind) && custom.include_voice === false) kindOff = 'Voice and stage channels are not themed';
				row.applyHolder.hidden = kindOff !== null;
				row.randomHolder.hidden = kindOff !== null;
				row.element.classList.toggle('is-off', !computed.included);
				if (!locked && row.emojiBtn) {
					const none = computed.included && computed.mode === 'none';
					row.emojiBtn.textContent = !computed.included ? '–' : (none ? '∅' : computed.emoji);
					row.emojiBtn.classList.toggle('is-auto', computed.included && computed.mode === 'auto');
					row.emojiBtn.classList.toggle('is-none', none);
					row.emojiBtn.disabled = !computed.included || random;
					row.emojiBtn.title = !computed.included
						? 'Not renamed'
						: (random ? 'Random: roll the dice'
							: (computed.mode === 'auto' ? 'Automatic: click to pick one' : (none ? 'No emoji: click to pick one' : 'Click to pick another')));
					row.nameInput.placeholder = stripDecoration(baseOf(channel)) || channel.live;
					row.nameInput.disabled = !computed.included;
					row.result.textContent = computed.included ? computed.full : (kindOff || 'Not renamed');
					row.result.title = row.result.textContent;
				}
				const parentClosed = channel.parent_id && collapsed.has(channel.parent_id);
				if (row.collapseBtn) {
					const open = !collapsed.has(channel.id);
					row.collapseBtn.setAttribute('aria-expanded', open ? 'true' : 'false');
					row.collapseBtn.classList.toggle('is-collapsed', !open);
				}
				const haystack = `${channel.live} ${channel.base} ${computed.full || ''}`.toLowerCase();
				// A filter shows matches even inside closed categories.
				row.element.hidden = filterText !== ''
					? !haystack.includes(filterText)
					: Boolean(parentClosed);
				if (!row.element.hidden) shown += 1;
			}
			const counter = body.querySelector('[data-channel-count]');
			if (counter) {
				counter.textContent = locked
					? `${theme.channels.filter((channel) => channel.themed).length} themed`
					: `${included} of ${theme.channels.length} renamed${filterText ? ` · ${shown} shown` : ''}`;
			}
		}

		function toggleCategory(categoryId) {
			if (collapsed.has(categoryId)) collapsed.delete(categoryId);
			else collapsed.add(categoryId);
			sessionSet(collapsedKey, [...collapsed]);
			refreshChannels();
		}

		function rollOne(id, channel) {
			const emojis = enabledEmojis(id);
			if (emojis.length === 0) return;
			const current = choiceOf(id, channel.id);
			let pool = emojis;
			if (emojis.length > 1 && current && current.emoji) pool = emojis.filter((emoji) => emoji !== current.emoji);
			setChoice(id, channel.id, { emoji: pool[Math.floor(Math.random() * pool.length)] });
		}

		function rollDice(id) {
			if (isLocked(id)) return;
			const names = computeNames(id);
			let rolled = 0;
			for (const channel of theme.channels) {
				const choice = choiceOf(id, channel.id);
				if (!choice || !choice.random || !names[channel.id].included) continue;
				rollOne(id, channel);
				rolled += 1;
			}
			if (rolled === 0) {
				D.toast('Turn on 🎲 for some channels first.', 'info');
				return;
			}
			changed();
			D.toast(`Rolled ${rolled} emoji${rolled === 1 ? '' : 's'}.`, 'success');
		}

		// --- emoji popovers (one element per editor)
		//
		// New emoji: Automatic, No emoji, this theme's emojis, and "Other
		// emojis" (every other theme's, by theme). Goes back to: no emoji, a
		// typed one, and the emoji library plus every theme's emojis. Which
		// groups are open is kept for the browser tab (sessionStorage).

		const popover = D.el('div', { className: 'cc-emoji-popover', attrs: { role: 'dialog', 'aria-label': 'Pick an emoji' }, hidden: true });
		document.body.appendChild(popover);
		let popoverAnchor = null;

		function openGroups() {
			const stored = sessionGet(OPEN_GROUPS_KEY);
			return new Set(Array.isArray(stored) ? stored : DEFAULT_OPEN_GROUPS);
		}

		function setGroupOpen(key, open) {
			const groups = openGroups();
			if (open) groups.add(key);
			else groups.delete(key);
			sessionSet(OPEN_GROUPS_KEY, [...groups]);
		}

		function emojiButton(emoji, current, pick) {
			return D.el('button', {
				className: `cc-popover-emoji${emoji === current ? ' is-picked' : ''}`,
				attrs: { type: 'button', 'aria-label': emoji },
				text: emoji,
				on: { click: () => pick(emoji) },
			});
		}

		/** A titled group that opens and closes; its grid is built when first opened. */
		function emojiGroup(key, title, emojis, current, pick, className = '') {
			const open = openGroups().has(key);
			const grid = D.el('div', { className: 'cc-popover-grid', hidden: !open });
			let built = false;
			const build = () => {
				if (built) return;
				built = true;
				grid.append(...emojis.map((emoji) => emojiButton(emoji, current, pick)));
			};
			if (open) build();
			const head = D.el('button', {
				className: 'cc-popover-group-head',
				attrs: { type: 'button', 'aria-expanded': open ? 'true' : 'false' },
				on: {
					click: () => {
						const opening = grid.hidden;
						if (opening) build();
						grid.hidden = !opening;
						head.setAttribute('aria-expanded', opening ? 'true' : 'false');
						setGroupOpen(key, opening);
						placePopover();
					},
				},
			}, [D.icon('chevron_right', 'cc-popover-chevron'), D.el('span', { text: title }), D.el('span', { className: 'cc-count', text: String(emojis.length) })]);
			return D.el('div', { className: `cc-popover-group ${className}`.trim() }, [head, grid]);
		}

		function optionButton(iconName, label, picked, onClick) {
			return D.el('button', {
				className: `cc-popover-auto${picked ? ' is-picked' : ''}`,
				attrs: { type: 'button' },
				on: { click: onClick },
			}, [D.icon(iconName), label]);
		}

		function showPopover(anchor, children) {
			popover.replaceChildren(...children);
			popover.hidden = false;
			popoverAnchor = anchor;
			placePopover();
			const first = popover.querySelector('.cc-popover-grid:not([hidden]) .is-picked, .cc-popover-auto.is-picked') || popover.querySelector('button');
			if (first) first.focus();
		}

		function placePopover() {
			if (popover.hidden || !popoverAnchor) return;
			const rect = popoverAnchor.getBoundingClientRect();
			popover.style.maxHeight = `${Math.max(160, window.innerHeight - 16)}px`;
			const width = popover.offsetWidth;
			const height = popover.offsetHeight;
			const left = Math.max(8, Math.min(rect.left, window.innerWidth - width - 8));
			const below = rect.bottom + 6;
			let top = below;
			if (below + height > window.innerHeight - 8) {
				top = rect.top - height - 6 >= 8 ? rect.top - height - 6 : Math.max(8, window.innerHeight - height - 8);
			}
			popover.style.left = `${left}px`;
			popover.style.top = `${top}px`;
		}

		/** The new emoji of a channel under theme `id`. */
		function openEmojiPopover(anchor, id, channel) {
			if (popoverAnchor === anchor) {
				closeEmojiPopover();
				return;
			}
			const choice = choiceOf(id, channel.id);
			const current = choice && typeof choice.emoji === 'string' ? choice.emoji : null;
			const pick = (emoji) => {
				setChoice(id, channel.id, { emoji });
				closeEmojiPopover();
				changed();
				anchor.focus();
			};
			const own = enabledEmojis(id);
			const off = new Set(presetOf(id).filter((item) => item.enabled === false).map((item) => item.emoji));
			const others = theme.themes
				.filter((item) => item.id !== id)
				.map((item) => ({
					item,
					emojis: presetOf(item.id).map((preset) => preset.emoji).filter((emoji) => !off.has(emoji) && !own.includes(emoji)),
				}))
				.filter((group) => group.emojis.length > 0);
			const otherOpen = openGroups().has('other');
			const otherBody = D.el('div', { className: 'cc-popover-other', hidden: !otherOpen },
				others.map(({ item, emojis }) => emojiGroup(`theme:${item.id}`, `${displayName(item.id)}`, emojis, current, pick, 'is-nested')));
			const otherHead = D.el('button', {
				className: 'cc-popover-group-head is-main',
				attrs: { type: 'button', 'aria-expanded': otherOpen ? 'true' : 'false' },
				on: {
					click: () => {
						const opening = otherBody.hidden;
						otherBody.hidden = !opening;
						otherHead.setAttribute('aria-expanded', opening ? 'true' : 'false');
						setGroupOpen('other', opening);
						placePopover();
					},
				},
			}, [D.icon('chevron_right', 'cc-popover-chevron'), D.el('span', { text: 'Other emojis' }), D.el('span', { className: 'cc-count', text: 'from other themes' })]);

			showPopover(anchor, [
				D.el('div', { className: 'cc-popover-options' }, [
					optionButton('autorenew', 'Automatic', current === null, () => pick(null)),
					optionButton('block', 'No emoji', current === '', () => pick('')),
				]),
				D.el('p', { className: 'cc-popover-label', text: `${displayName(id)} preset` }),
				own.length
					? D.el('div', { className: 'cc-popover-grid' }, own.map((emoji) => emojiButton(emoji, current, pick)))
					: D.el('p', { className: 'cc-popover-empty', text: 'Every emoji of this preset is off.' }),
				others.length ? D.el('div', { className: 'cc-popover-group' }, [otherHead, otherBody]) : null,
			].filter(Boolean));
		}

		/** Any emoji (or none) for the name a channel goes back to. */
		function openLibraryPopover(anchor, current, onPick) {
			if (popoverAnchor === anchor) {
				closeEmojiPopover();
				return;
			}
			const pick = (emoji) => {
				onPick(emoji);
				closeEmojiPopover();
				anchor.focus();
			};
			const typed = D.el('input', {
				className: 'form-input cc-input cc-popover-input',
				attrs: { type: 'text', placeholder: 'Type or paste an emoji', 'aria-label': 'Type or paste an emoji', autocomplete: 'off' },
				on: {
					keydown: (event) => {
						if (event.key === 'Enter') {
							event.preventDefault();
							useTyped();
						}
					},
				},
			});
			const useTyped = () => {
				const value = typed.value.trim();
				if (!isSingleEmoji(value)) {
					typed.classList.add('is-invalid');
					D.toast('Type or paste one emoji.', 'warning');
					return;
				}
				pick(value);
			};
			const themeEmojis = [...new Set(theme.themes.flatMap((item) => presetOf(item.id).map((preset) => preset.emoji)))];
			const library = window.BotEmojiLibrary || [];
			showPopover(anchor, [
				D.el('div', { className: 'cc-popover-options' }, [
					optionButton('block', 'No emoji', current === '', () => pick('')),
				]),
				D.el('div', { className: 'cc-popover-typed' }, [
					typed,
					D.el('button', { className: 'btn btn-secondary cc-small-btn', attrs: { type: 'button' }, on: { click: useTyped } }, ['Use']),
				]),
				emojiGroup('themes', 'Theme emojis', themeEmojis, current, pick),
				...library.map((category) => emojiGroup(`lib:${category.id}`, category.name, category.emojis, current, pick)),
			]);
		}

		function closeEmojiPopover() {
			popover.hidden = true;
			popoverAnchor = null;
		}

		const onDocumentDown = (event) => {
			if (!popover.hidden && !popover.contains(event.target) && event.target !== popoverAnchor) closeEmojiPopover();
		};
		const onKey = (event) => {
			if (event.key === 'Escape' && !popover.hidden) {
				const anchor = popoverAnchor;
				closeEmojiPopover();
				if (anchor) anchor.focus();
			}
		};
		const onScroll = (event) => {
			if (!popover.hidden && !popover.contains(event.target)) closeEmojiPopover();
		};
		document.addEventListener('mousedown', onDocumentDown);
		document.addEventListener('keydown', onKey);
		window.addEventListener('scroll', onScroll, true);
		window.addEventListener('resize', placePopover);

		const onSelect = () => {
			refreshPicker();
			renderBody();
		};
		themeListeners.add(onSelect);

		refreshPicker();
		renderBody();

		return {
			get: canonical,
			extras,
			problem,
			destroy: () => {
				for (const cleanup of cleanups.splice(0)) cleanup();
				themeListeners.delete(onSelect);
				document.removeEventListener('mousedown', onDocumentDown);
				document.removeEventListener('keydown', onKey);
				window.removeEventListener('scroll', onScroll, true);
				window.removeEventListener('resize', placePopover);
				popover.remove();
			},
		};
	}

	// ---------------------------------------------------------------- errors

	function showError(result) {
		document.getElementById('pageBody').hidden = true;
		const box = document.getElementById('pageError');
		box.hidden = false;
		const notFound = result.status === 404;
		const denied = result.status === 401 || result.status === 403;
		document.getElementById('commandName').textContent = commandName || '?';
		document.getElementById('commandDescription').textContent = notFound ? 'Not found.' : 'Unavailable.';
		document.getElementById('crumbCommand').textContent = `/${commandName}`;
		const crumbGuild = document.getElementById('crumbGuild');
		crumbGuild.textContent = 'Server';
		crumbGuild.href = `/servers/${encodeURIComponent(guildId)}/configs`;
		const pill = document.getElementById('settingsStatus');
		pill.dataset.state = 'error';
		pill.querySelector('.material-symbols-outlined').textContent = 'error';
		document.getElementById('settingsStatusText').textContent = 'Unavailable';
		box.replaceChildren(D.emptyState({
			iconName: notFound ? 'search_off' : (denied ? 'lock' : 'error'),
			title: notFound ? 'Nothing to configure here' : (denied ? 'You cannot change these settings' : 'Could not load the settings'),
			desc: result.error,
			tone: denied ? 'info' : 'error',
			action: D.el('a', { className: 'btn btn-secondary', href: `/servers/${encodeURIComponent(guildId)}/configs` }, [D.icon('arrow_back'), 'Back to the server']),
		}));
	}

	function clone(value) {
		return JSON.parse(JSON.stringify(value));
	}

	function init() {
		// /servers/{guild_id}/configs/{command}
		const segments = D.pathSegments();
		guildId = segments[1] || '';
		commandName = segments[3] || '';

		// The bar is position: fixed. Inside the page it would be placed
		// against any ancestor with a transform, filter, or animation of
		// those, so it lives directly under <body>.
		document.body.appendChild(document.getElementById('unsavedBar'));

		document.getElementById('settingsForm').addEventListener('submit', (event) => event.preventDefault());
		document.getElementById('saveBtn').addEventListener('click', () => save(currentValues(), 'Settings saved.', currentExtras()));
		document.getElementById('discardBtn').addEventListener('click', () => {
			renderForm(saved);
			updateDirty();
			D.toast('Changes discarded.', 'info');
		});
		document.getElementById('resetDefaultsBtn').addEventListener('click', resetToDefaults);
		window.addEventListener('beforeunload', (event) => {
			if (isDirty()) {
				event.preventDefault();
				event.returnValue = '';
			}
		});
		load();
	}

	if (document.readyState === 'loading') {
		document.addEventListener('DOMContentLoaded', init);
	} else {
		init();
	}
})();
