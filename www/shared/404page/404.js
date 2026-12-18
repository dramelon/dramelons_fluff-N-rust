/**
 * 404 page controller, shared by every site.
 * The server already fills in the path and host; this shows the full origin
 * (with its protocol) and wires up the Go Back button.
 * Ported from the old dashboard's controllers/error404.js.
 */
document.addEventListener('DOMContentLoaded', () => {
	const currentOrigin = window.location.origin;

	const originDisplay = document.getElementById('originDisplay');
	if (originDisplay) {
		originDisplay.textContent = currentOrigin;
	}

	const goBackBtn = document.getElementById('goBackBtn');
	if (goBackBtn) {
		goBackBtn.addEventListener('click', () => {
			if (window.history.length > 1) {
				window.history.back();
			} else {
				window.location.href = '/';
			}
		});
	}
});
