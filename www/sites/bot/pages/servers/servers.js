/**
 * Server list controller (bot site /servers). Loads each section from
 * GET /v1/bot/servers?section=managed|inviteable&q=&page=, 50 servers a
 * page, filtered on the server by name or ID. The search text and pages are
 * kept in the URL (?q=&page=&invite_page=) so a reload or a shared link
 * shows the same list. The top navbar's search box searches here too.
 * Uses window.BotDashboard (dashboard.js).
 */
(function () {
	'use strict';

	const D = window.BotDashboard;
	const API = '/v1/bot/servers';
	const SEARCH_DELAY_MS = 250;

	const sections = {
		managed: { grid: 'managedGrid', pager: 'managedPager', count: 'managedCount', param: 'page', page: 1, request: 0 },
		inviteable: { grid: 'inviteGrid', pager: 'invitePager', count: 'inviteCount', param: 'invite_page', page: 1, request: 0 },
	};
	let query = '';
	let searchTimer = null;

	function readUrl() {
		const params = new URLSearchParams(window.location.search);
		query = (params.get('q') || '').slice(0, 100);
		for (const section of Object.values(sections)) {
			const page = parseInt(params.get(section.param) || '1', 10);
			section.page = Number.isFinite(page) && page > 0 ? page : 1;
		}
	}

	function writeUrl() {
		const params = new URLSearchParams();
		if (query) params.set('q', query);
		for (const section of Object.values(sections)) {
			if (section.page > 1) params.set(section.param, String(section.page));
		}
		const search = params.toString();
		const url = window.location.pathname + (search ? `?${search}` : '');
		window.history.replaceState(null, '', url);
	}

	async function load(name) {
		const section = sections[name];
		const grid = document.getElementById(section.grid);
		const requestId = ++section.request;
		grid.setAttribute('aria-busy', 'true');
		if (!grid.querySelector('.server-card')) grid.replaceChildren(...D.skeletons(3));

		const params = new URLSearchParams({ section: name, page: String(section.page) });
		if (query) params.set('q', query);
		const result = await D.fetchJson(`${API}?${params}`);
		if (requestId !== section.request) return; // A newer search is running.

		grid.setAttribute('aria-busy', 'false');
		if (!result.ok) {
			renderError(name, result);
			return;
		}
		const data = result.data;
		section.page = data.page;
		writeUrl();
		document.getElementById(section.count).textContent = D.formatNumber(data.total);
		if (name === 'managed') renderBotStatus(data);
		if (name === 'inviteable') renderInviteLink(data);
		renderList(name, data);
		D.renderPager(document.getElementById(section.pager), {
			page: data.page,
			pages: data.pages,
			onChange: (page) => {
				section.page = page;
				load(name);
				grid.closest('section').scrollIntoView({ behavior: D.reduceMotion ? 'auto' : 'smooth', block: 'start' });
			},
		});
		if (name === 'managed') updateResultCount(data);
	}

	function renderList(name, data) {
		const grid = document.getElementById(sections[name].grid);
		if (data.items.length > 0) {
			grid.replaceChildren(...data.items.map((guild) => (
				name === 'managed' ? managedCard(guild) : inviteCard(guild)
			)));
			return;
		}
		grid.replaceChildren(emptyFor(name, data));
	}

	function emptyFor(name, data) {
		if (data.needs_login) {
			return D.emptyState({
				iconName: name === 'managed' ? 'login' : 'add_to_photos',
				title: 'Log in with Discord to see these servers',
				desc: name === 'managed'
					? 'Your servers appear here once you log in. Discord login is not available yet.'
					: 'Discord login is not available yet, so the dashboard cannot list your servers. You can still invite the bot to any server you manage with the button above.',
				tone: 'info',
			});
		}
		if (data.query) {
			return D.emptyState({
				iconName: 'search_off',
				title: 'No servers match your search',
				desc: `Nothing here matches “${data.query}”. Try part of the name, or the full server ID.`,
			});
		}
		if (!data.bot_online) {
			return D.emptyState({
				iconName: 'cloud_off',
				title: 'The bot is not connected',
				desc: 'No servers are loaded while the bot is offline (or running with RUN_BOT=false).',
				tone: 'error',
			});
		}
		return D.emptyState({
			iconName: 'dns',
			title: 'No servers yet',
			desc: 'The bot is not in any server you can configure. Invite it to one of yours below.',
		});
	}

	function renderError(name, result) {
		const section = sections[name];
		const grid = document.getElementById(section.grid);
		document.getElementById(section.count).textContent = '–';
		document.getElementById(section.pager).hidden = true;
		const unauthorized = result.status === 401 || result.status === 403;
		grid.replaceChildren(D.emptyState({
			iconName: unauthorized ? 'lock' : 'error',
			title: unauthorized ? 'You need to log in' : 'Could not load the servers',
			desc: result.error,
			tone: unauthorized ? 'info' : 'error',
			action: unauthorized ? null : D.el('button', {
				className: 'btn btn-secondary',
				attrs: { type: 'button' },
				on: { click: () => load(name) },
			}, [D.icon('refresh'), 'Try again']),
		}));
		if (name === 'managed') renderBotStatus(null);
	}

	function managedCard(guild) {
		const badges = D.el('div', { className: 'server-card-badges' });
		if (guild.theme) {
			badges.appendChild(D.el('span', {
				className: 'dash-chip is-primary',
				title: `${guild.theme.name} channel theme is on`,
			}, [`${guild.theme.emoji} ${guild.theme.name}`]));
		}
		badges.appendChild(guild.configured_commands > 0
			? D.el('span', { className: 'dash-chip is-success' }, [D.icon('check_circle'), `${guild.configured_commands} configured`])
			: D.el('span', { className: 'dash-chip' }, [D.icon('tune'), 'Default settings']));

		return D.el('a', {
			className: 'server-card',
			href: `/servers/${encodeURIComponent(guild.id)}/configs`,
			attrs: { 'aria-label': `Configure ${guild.name}` },
		}, [
			D.serverAvatar(guild),
			D.el('div', { className: 'server-card-body' }, [
				D.el('h3', { className: 'server-card-name', text: guild.name, title: guild.name }),
				D.el('p', {
					className: 'server-card-meta',
					text: `${D.formatNumber(guild.member_count)} members · ${D.formatNumber(guild.channel_count)} channels`,
				}),
				badges,
			]),
			D.icon('chevron_right', 'server-card-arrow'),
		]);
	}

	function inviteCard(guild) {
		return D.el('div', { className: 'server-card is-invite' }, [
			D.serverAvatar(guild),
			D.el('div', { className: 'server-card-body' }, [
				D.el('h3', { className: 'server-card-name', text: guild.name, title: guild.name }),
				D.el('span', { className: 'dash-chip is-info' }, [D.icon('shield_person'), 'You can manage this server']),
			]),
			guild.invite_url ? D.el('a', {
				className: 'btn-server-action btn-invite',
				href: guild.invite_url,
				attrs: { target: '_blank', rel: 'noopener noreferrer', 'aria-label': `Add the bot to ${guild.name}` },
			}, [D.icon('add'), 'Add bot']) : null,
		]);
	}

	function renderBotStatus(data) {
		const pill = document.getElementById('botStatusPill');
		const text = document.getElementById('botStatusText');
		if (!data) {
			pill.dataset.state = 'offline';
			text.textContent = 'Status unknown';
			return;
		}
		pill.dataset.state = data.bot_online ? 'online' : 'offline';
		text.textContent = data.bot_online
			? `${data.bot_name || 'Bot'} is online`
			: 'Bot offline';
		document.getElementById('localNotice').hidden = data.viewer !== 'local';
	}

	function renderInviteLink(data) {
		const link = document.getElementById('inviteAnyLink');
		if (data.invite_url) {
			link.href = data.invite_url;
			link.hidden = false;
		} else {
			link.hidden = true;
		}
	}

	function updateResultCount(data) {
		const counter = document.getElementById('resultCount');
		if (!data.query) {
			counter.textContent = data.total ? `${D.formatNumber(data.total)} servers` : '';
			return;
		}
		counter.textContent = `${D.formatNumber(data.total)} match${data.total === 1 ? '' : 'es'} for “${data.query}”`;
	}

	function search(text) {
		const next = text.trim().slice(0, 100);
		document.getElementById('serverSearchClear').hidden = next === '';
		if (next === query) return;
		query = next;
		for (const section of Object.values(sections)) section.page = 1;
		clearTimeout(searchTimer);
		searchTimer = setTimeout(() => {
			load('managed');
			load('inviteable');
		}, SEARCH_DELAY_MS);
	}

	function init() {
		readUrl();
		const input = document.getElementById('serverSearchInput');
		const clear = document.getElementById('serverSearchClear');
		input.value = query;
		clear.hidden = query === '';
		input.addEventListener('input', () => search(input.value));
		input.addEventListener('keydown', (event) => {
			if (event.key === 'Escape' && input.value) {
				input.value = '';
				search('');
			}
		});
		clear.addEventListener('click', () => {
			input.value = '';
			search('');
			input.focus();
		});
		// The top navbar's search box searches this list too.
		document.addEventListener('navbarsearch', (event) => {
			input.value = event.detail.query;
			search(event.detail.query);
		});

		load('managed');
		load('inviteable');
	}

	if (document.readyState === 'loading') {
		document.addEventListener('DOMContentLoaded', init);
	} else {
		init();
	}
})();
