/**
 * Helpers shared by the bot dashboard's server pages (servers.js,
 * server_configs.js, command_config.js), served as /scripts/dashboard.js
 * before each page's controller. Exposes `window.BotDashboard`.
 *
 * Text from the server (server, channel, and command names) is always set
 * with textContent through `el()`, never as HTML.
 */
(function () {
	'use strict';

	const reduceMotion = window.matchMedia('(prefers-reduced-motion: reduce)').matches;

	/**
	 * Builds an element. `props`: className, text, title, href, attrs
	 * (attributes), dataset, on (event listeners), hidden. `children`:
	 * elements, strings (added as text), or null (skipped).
	 */
	function el(tag, props = {}, children = []) {
		const node = document.createElement(tag);
		if (props.className) node.className = props.className;
		if (props.text !== undefined && props.text !== null) node.textContent = String(props.text);
		if (props.title) node.title = props.title;
		if (props.href) node.setAttribute('href', props.href);
		if (props.hidden) node.hidden = true;
		for (const [name, value] of Object.entries(props.attrs || {})) {
			if (value !== null && value !== undefined && value !== false) node.setAttribute(name, value === true ? '' : String(value));
		}
		for (const [name, value] of Object.entries(props.dataset || {})) {
			node.dataset[name] = String(value);
		}
		for (const [name, listener] of Object.entries(props.on || {})) {
			node.addEventListener(name, listener);
		}
		for (const child of [].concat(children)) {
			if (child === null || child === undefined || child === false) continue;
			node.appendChild(typeof child === 'string' || typeof child === 'number'
				? document.createTextNode(String(child))
				: child);
		}
		return node;
	}

	/** A Material Symbols icon, hidden from screen readers. */
	function icon(name, className = '') {
		return el('span', {
			className: `material-symbols-outlined ${className}`.trim(),
			text: name,
			attrs: { 'aria-hidden': 'true' },
		});
	}

	/** Up to three initials of a server name, for servers without an icon. */
	function initials(name) {
		const letters = String(name || '')
			.split(/\s+/)
			.filter(Boolean)
			.map((word) => Array.from(word)[0])
			.join('');
		return Array.from(letters).slice(0, 3).join('').toUpperCase() || '?';
	}

	/** A server's icon, falling back to its initials. */
	function serverAvatar(guild, className = '') {
		const wrap = el('div', { className: `dash-avatar ${className}`.trim() });
		const fallback = el('span', { className: 'dash-avatar-initials', text: initials(guild.name) });
		if (guild.icon_url) {
			const img = el('img', {
				className: 'dash-avatar-img',
				attrs: { src: sizedIcon(guild.icon_url, 128), alt: '', loading: 'lazy', decoding: 'async' },
			});
			img.addEventListener('error', () => img.replaceWith(fallback));
			wrap.appendChild(img);
		} else {
			wrap.appendChild(fallback);
		}
		return wrap;
	}

	function sizedIcon(url, size) {
		try {
			const parsed = new URL(url);
			if (parsed.hostname === 'cdn.discordapp.com') parsed.searchParams.set('size', String(size));
			return parsed.toString();
		} catch (_) {
			return url;
		}
	}

	/**
	 * Fetches JSON. Resolves to { ok, status, data, error }, where `error`
	 * is a message to show (the API's `error` field, or a generic one).
	 */
	async function fetchJson(url, options = {}) {
		try {
			const response = await fetch(url, {
				credentials: 'same-origin',
				...options,
				headers: { Accept: 'application/json', ...(options.headers || {}) },
			});
			let data = null;
			try {
				data = await response.json();
			} catch (_) {
				data = null;
			}
			const error = response.ok
				? null
				: (data && typeof data.error === 'string' ? data.error : `The server answered ${response.status}.`);
			return { ok: response.ok, status: response.status, data, error };
		} catch (_) {
			return { ok: false, status: 0, data: null, error: 'Could not reach the server. Check your connection and try again.' };
		}
	}

	/** An empty, error, or sign-in state. `tone`: '' | 'error' | 'info'. */
	function emptyState({ iconName = 'inbox', title, desc, tone = '', action = null }) {
		return el('div', { className: `empty-state dash-empty ${tone ? `is-${tone}` : ''}`.trim() }, [
			icon(iconName, 'empty-icon'),
			el('h3', { className: 'empty-title', text: title }),
			desc ? el('p', { className: 'empty-desc', text: desc }) : null,
			action,
		]);
	}

	/** Grey placeholder cards while a list loads. */
	function skeletons(count, className = 'dash-skeleton-card') {
		const items = [];
		for (let i = 0; i < count; i += 1) {
			items.push(el('div', { className, attrs: { 'aria-hidden': 'true' } }, [
				el('div', { className: 'dash-skeleton-avatar' }),
				el('div', { className: 'dash-skeleton-lines' }, [
					el('div', { className: 'dash-skeleton-line' }),
					el('div', { className: 'dash-skeleton-line is-short' }),
				]),
			]));
		}
		return items;
	}

	/**
	 * Fills a <nav> with Previous / "Page x of y" / Next, or hides it when
	 * there is one page. `onChange(page)` runs on a click.
	 */
	function renderPager(nav, { page, pages, onChange }) {
		nav.replaceChildren();
		nav.hidden = pages <= 1;
		if (pages <= 1) return;
		const button = (label, iconName, target, disabled, iconFirst) => el('button', {
			className: 'btn btn-secondary dash-pager-btn',
			attrs: { type: 'button', disabled },
			on: { click: () => onChange(target) },
		}, iconFirst ? [icon(iconName), label] : [label, icon(iconName)]);
		nav.append(
			button('Previous', 'chevron_left', page - 1, page <= 1, true),
			el('span', { className: 'dash-pager-info', text: `Page ${page} of ${pages}` }),
			button('Next', 'chevron_right', page + 1, page >= pages, false),
		);
	}

	const numberFormat = new Intl.NumberFormat();
	function formatNumber(value) {
		return numberFormat.format(Number(value) || 0);
	}

	/** "in 4 minutes" / "3 hours ago" for Unix seconds. */
	function relativeTime(unixSeconds) {
		const diff = unixSeconds - Date.now() / 1000;
		const units = [['day', 86400], ['hour', 3600], ['minute', 60], ['second', 1]];
		const format = new Intl.RelativeTimeFormat(undefined, { numeric: 'auto' });
		for (const [unit, seconds] of units) {
			if (Math.abs(diff) >= seconds || unit === 'second') {
				return format.format(Math.round(diff / seconds), unit);
			}
		}
		return '';
	}

	/** The path segments of the current URL: /servers/1/configs -> ['servers', '1', 'configs']. */
	function pathSegments() {
		return window.location.pathname.split('/').filter(Boolean).map((part) => {
			try {
				return decodeURIComponent(part);
			} catch (_) {
				return part;
			}
		});
	}

	function toast(message, type = 'info') {
		if (window.CustomModal && typeof window.CustomModal.toast === 'function') {
			window.CustomModal.toast(message, { type });
		}
	}

	async function copyText(text, label) {
		try {
			await navigator.clipboard.writeText(text);
			toast(`${label} copied.`, 'success');
		} catch (_) {
			toast(`Could not copy the ${label.toLowerCase()}.`, 'error');
		}
	}

	/** Text shown for a channel in pickers and previews. */
	const CHANNEL_KIND_ICONS = {
		text: 'tag',
		announcement: 'campaign',
		voice: 'volume_up',
		stage: 'podium',
		category: 'folder',
		forum: 'forum',
		media: 'perm_media',
		other: 'tag',
	};
	const CHANNEL_KIND_PREFIX = {
		text: '#',
		announcement: '📢',
		voice: '🔊',
		stage: '🎙️',
		category: '📁',
		forum: '💬',
		media: '🖼️',
		other: '#',
	};
	function channelLabel(channel) {
		const prefix = CHANNEL_KIND_PREFIX[channel.kind] || '#';
		return prefix === '#' ? `#${channel.name}` : `${prefix} ${channel.name}`;
	}

	window.BotDashboard = {
		el,
		icon,
		initials,
		serverAvatar,
		fetchJson,
		emptyState,
		skeletons,
		renderPager,
		formatNumber,
		relativeTime,
		pathSegments,
		toast,
		copyText,
		channelLabel,
		CHANNEL_KIND_ICONS,
		reduceMotion,
	};
})();
