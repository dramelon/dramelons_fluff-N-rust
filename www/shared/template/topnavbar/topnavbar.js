/**
 * Top navigation bar controller (www/shared/template/topnavbar/).
 * Ported from the old dashboard's public/controllers/topnavbar.js and the
 * navbar parts of pagetemplate.js. The account widget is rendered by
 * pagetemplate.js.
 *
 * Search: the bar sends a "navbarsearch" event on document as the user types
 * and when they press Enter. A page that wants search listens for it:
 *   document.addEventListener('navbarsearch', (e) => filter(e.detail.query));
 * `e.detail.submitted` is true for Enter.
 */
(function () {
	'use strict';

	function init() {
		const topNavbar = document.getElementById('topNavbar');
		if (!topNavbar) return;

		// Glassy navbar once the page scrolls.
		const onScroll = () => topNavbar.classList.toggle('scrolled', window.scrollY > 15);
		window.addEventListener('scroll', onScroll, { passive: true });
		onScroll();

		const searchInput = document.getElementById('navbarSearchInput');
		if (searchInput) {
			const send = (submitted) => {
				document.dispatchEvent(new CustomEvent('navbarsearch', {
					detail: { query: searchInput.value.trim(), submitted }
				}));
			};
			searchInput.addEventListener('input', () => send(false));
			searchInput.addEventListener('keydown', (event) => {
				if (event.key === 'Enter') {
					event.preventDefault();
					send(true);
				}
			});
		}

		// Notifications are not ported; the button says so.
		const notificationsBtn = document.getElementById('navbarNotificationsBtn');
		if (notificationsBtn) {
			notificationsBtn.addEventListener('click', () => {
				if (window.CustomModal && typeof window.CustomModal.toast === 'function') {
					window.CustomModal.toast('You have no notifications.', { type: 'info' });
				}
			});
		}

		// Without a sidebar there is nothing for the menu button to open.
		const toggleBtn = document.getElementById('sidebarToggleBtn');
		if (toggleBtn && !document.getElementById('sidebar')) {
			toggleBtn.hidden = true;
		}
	}

	if (document.readyState === 'loading') {
		document.addEventListener('DOMContentLoaded', init);
	} else {
		init();
	}
})();
