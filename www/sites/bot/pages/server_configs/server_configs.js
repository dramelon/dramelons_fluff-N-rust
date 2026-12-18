/**
 * Server settings home (bot site /servers/{guild_id}/configs). Loads
 * GET /v1/bot/servers/{guild_id} and shows the server, its commands (each
 * opens /servers/{guild_id}/configs/{command}), and its other
 * configurations. Commands can be filtered by name and category.
 * Uses window.BotDashboard (dashboard.js).
 */
(function () {
	'use strict';

	const D = window.BotDashboard;
	const CATEGORY_NAMES = {
		all: 'All',
		fun: 'Fun',
		qol: 'Utility',
		admin: 'Admin',
		minecraft: 'Minecraft',
	};

	let guildId = null;
	let commands = [];
	let filterText = '';
	let filterCategory = 'all';

	function configsUrl(command) {
		return `/servers/${encodeURIComponent(guildId)}/configs/${encodeURIComponent(command)}`;
	}

	async function load() {
		const result = await D.fetchJson(`/v1/bot/servers/${encodeURIComponent(guildId)}`);
		if (!result.ok) {
			showError(result);
			return;
		}
		const { guild, theme, features } = result.data;
		commands = result.data.commands;
		renderGuild(guild, theme);
		renderCategories();
		renderCommands();
		renderFeatures(features);
	}

	function renderGuild(guild, theme) {
		document.title = `${guild.name} - Server Settings`;
		document.getElementById('crumbGuild').textContent = guild.name;
		document.getElementById('guildName').textContent = guild.name;
		document.getElementById('guildAvatarSlot').replaceChildren(D.serverAvatar(guild, 'is-large'));
		document.getElementById('guildId').textContent = guild.id;
		const copy = document.getElementById('copyGuildId');
		copy.disabled = false;
		copy.addEventListener('click', () => D.copyText(guild.id, 'Server ID'));

		document.getElementById('statMembers').textContent = D.formatNumber(guild.member_count);
		document.getElementById('statChannels').textContent = D.formatNumber(guild.channel_count);
		document.getElementById('statChannelsLabel').textContent =
			`Channels · ${guild.text_channel_count} text · ${guild.voice_channel_count} voice`;
		document.getElementById('statConfigured').textContent =
			`${commands.filter((command) => command.configured).length} / ${commands.filter((command) => command.setting_count > 0).length}`;
		document.getElementById('statTheme').textContent = theme ? `${theme.emoji} ${theme.name}` : 'Original';
	}

	function renderCategories() {
		const chips = document.getElementById('categoryChips');
		const categories = ['all', ...new Set(commands.map((command) => command.category))];
		chips.replaceChildren(...categories.map((category) => D.el('button', {
			className: `filter-chip${category === filterCategory ? ' active' : ''}`,
			text: CATEGORY_NAMES[category] || category,
			attrs: { type: 'button', 'aria-pressed': category === filterCategory ? 'true' : 'false' },
			on: {
				click: () => {
					filterCategory = category;
					renderCategories();
					renderCommands();
				},
			},
		})));
	}

	function renderCommands() {
		const grid = document.getElementById('commandGrid');
		const needle = filterText.toLowerCase().replace(/^\//, '');
		const shown = commands.filter((command) => (
			(filterCategory === 'all' || command.category === filterCategory) &&
			(!needle || command.name.includes(needle) || command.description.toLowerCase().includes(needle))
		));
		document.getElementById('commandCount').textContent = String(commands.length);
		if (shown.length === 0) {
			grid.replaceChildren(D.emptyState({
				iconName: 'search_off',
				title: 'No commands match',
				desc: 'Try another name or category.',
			}));
			return;
		}
		grid.replaceChildren(...shown.map(commandCard));
	}

	function commandCard(command) {
		let state;
		if (command.setting_count === 0) {
			state = D.el('span', { className: 'dash-chip' }, [D.icon('info'), 'No settings']);
		} else if (command.configured) {
			state = D.el('span', { className: 'dash-chip is-success' }, [D.icon('check_circle'), 'Customized']);
		} else {
			state = D.el('span', { className: 'dash-chip' }, [D.icon('tune'), 'Default settings']);
		}
		const chips = D.el('div', { className: 'command-card-chips' }, [
			D.el('span', { className: 'dash-chip is-info', text: CATEGORY_NAMES[command.category] || command.category }),
			state,
			command.status ? D.el('span', { className: 'dash-chip is-primary', text: command.status }) : null,
		]);
		return D.el('a', {
			className: 'command-card',
			href: configsUrl(command.name),
			attrs: { 'aria-label': `Settings of /${command.name}` },
		}, [
			D.el('div', { className: 'command-card-icon' }, [D.icon(command.icon || 'terminal')]),
			D.el('div', { className: 'command-card-body' }, [
				D.el('h3', { className: 'command-card-name' }, [D.el('span', { className: 'command-slash', text: '/' }), command.name]),
				D.el('p', { className: 'command-card-desc', text: command.description }),
				chips,
			]),
			D.icon('chevron_right', 'command-card-arrow'),
		]);
	}

	function renderFeatures(features) {
		const grid = document.getElementById('featureGrid');
		grid.replaceChildren(...features.map((feature) => D.el('div', {
			className: `feature-card${feature.available ? '' : ' is-soon'}`,
			attrs: { 'aria-disabled': feature.available ? null : 'true' },
		}, [
			D.el('div', { className: 'command-card-icon' }, [D.icon(feature.icon)]),
			D.el('div', { className: 'command-card-body' }, [
				D.el('h3', { className: 'feature-card-name', text: feature.name }),
				D.el('p', { className: 'command-card-desc', text: feature.description }),
				feature.available ? null : D.el('span', { className: 'dash-chip is-warning' }, [D.icon('schedule'), 'Coming soon']),
			]),
		])));
	}

	function showError(result) {
		document.getElementById('pageBody').hidden = true;
		const box = document.getElementById('pageError');
		box.hidden = false;
		const notFound = result.status === 404;
		const denied = result.status === 401 || result.status === 403;
		document.getElementById('guildName').textContent = notFound ? 'Server not found' : 'Server settings';
		document.getElementById('crumbGuild').textContent = notFound ? 'Not found' : 'Unavailable';
		box.replaceChildren(D.emptyState({
			iconName: notFound ? 'search_off' : (denied ? 'lock' : 'error'),
			title: notFound ? 'This server is not available' : (denied ? 'You cannot open this server' : 'Could not load this server'),
			desc: result.error,
			tone: denied ? 'info' : 'error',
			action: D.el('a', { className: 'btn btn-secondary', href: '/servers' }, [D.icon('arrow_back'), 'Back to servers']),
		}));
	}

	function init() {
		// /servers/{guild_id}/configs
		guildId = D.pathSegments()[1] || '';
		document.getElementById('commandGrid').replaceChildren(...D.skeletons(2));
		const input = document.getElementById('commandSearchInput');
		input.addEventListener('input', () => {
			filterText = input.value.trim();
			renderCommands();
		});
		document.addEventListener('navbarsearch', (event) => {
			input.value = event.detail.query;
			filterText = event.detail.query.trim();
			renderCommands();
		});
		load();
	}

	if (document.readyState === 'loading') {
		document.addEventListener('DOMContentLoaded', init);
	} else {
		init();
	}
})();
