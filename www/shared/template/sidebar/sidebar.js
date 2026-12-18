/**
 * Sidebar controller (www/shared/template/sidebar/).
 * Ported from the old dashboard's public/controllers/sidebar.js and the
 * sidebar parts of pagetemplate.js. Links and the active link come from the
 * server (the site's config/navigation.json); the account widget is rendered
 * by pagetemplate.js.
 */
(function () {
	'use strict';

	function setOpen(open) {
		document.body.classList.toggle('mobile-sidebar-open', open);
		const toggleBtn = document.getElementById('sidebarToggleBtn');
		if (toggleBtn) toggleBtn.setAttribute('aria-expanded', String(open));
	}

	/**
	 * The top navbar's menu button opens the sidebar on small screens.
	 */
	function setupToggle(sidebar) {
		const toggleBtn = document.getElementById('sidebarToggleBtn');
		if (toggleBtn) {
			toggleBtn.addEventListener('click', (e) => {
				e.preventDefault();
				setOpen(!document.body.classList.contains('mobile-sidebar-open'));
			});
		}

		// Close when the window grows to desktop size.
		window.addEventListener('resize', () => {
			if (window.innerWidth > 768) setOpen(false);
		});

		// Close on a click outside the sidebar, or on Escape.
		document.addEventListener('click', (e) => {
			if (!document.body.classList.contains('mobile-sidebar-open')) return;
			if (!sidebar.contains(e.target) && !(toggleBtn && toggleBtn.contains(e.target))) {
				setOpen(false);
			}
		});
		document.addEventListener('keydown', (e) => {
			if (e.key === 'Escape' && document.body.classList.contains('mobile-sidebar-open')) {
				setOpen(false);
			}
		});
	}

	/**
	 * Bot avatar, name, and online dot, when the brand has "bot_status" on.
	 */
	async function fetchBotStatus() {
		const brand = document.querySelector('.sidebar-brand[data-bot-status]');
		const endpoint = window.PageTemplate && window.PageTemplate.endpoints.status;
		if (!brand || !endpoint) return;
		try {
			const res = await fetch(endpoint);
			if (!res.ok) return;
			const data = await res.json();

			const botAvatar = document.getElementById('botAvatar');
			const botTagName = document.getElementById('botTagName');
			const statusDot = document.getElementById('sidebarStatusDot');

			if (botAvatar && data.bot && data.bot.avatarUrl) {
				botAvatar.src = data.bot.avatarUrl;
			}
			if (botTagName && data.bot && data.bot.username) {
				botTagName.textContent = data.bot.username;
			}
			if (statusDot) {
				statusDot.className = 'sidebar-status-dot';
				if (data.status === 'online' || data.isOnline) {
					statusDot.classList.add('online');
				} else if (data.status === 'starting') {
					statusDot.classList.add('starting');
				}
			}
		} catch (err) {
			console.warn('[Sidebar] Bot status fetch failed:', err);
		}
	}

	function init() {
		const sidebar = document.getElementById('sidebar');
		if (!sidebar) return;
		setupToggle(sidebar);
		fetchBotStatus();
	}

	if (document.readyState === 'loading') {
		document.addEventListener('DOMContentLoaded', init);
	} else {
		init();
	}
})();
