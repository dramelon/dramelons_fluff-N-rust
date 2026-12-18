/**
 * Footer controller (www/shared/template/footer/).
 * Ported from the old dashboard's public/controllers/footer.js.
 */
(function () {
	'use strict';
	const yearEl = document.getElementById('footerCurrentYear');
	if (yearEl) {
		yearEl.textContent = new Date().getFullYear().toString();
	}
})();
