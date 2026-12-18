/**
 * Page template controller: runs on every page that uses the "page" template
 * (www/shared/template/page/template.html), before the parts' scripts
 * (topnavbar.js, sidebar.js, footer.js) and the page's own controller.
 * Ported from the old dashboard's public/controllers/pagetemplate.js.
 *
 * It handles the loading overlay, avatar fallbacks, local links, the account
 * widget (login button or user card) in every [data-account] element, and
 * the profile settings modal. Parts and pages use `window.PageTemplate`.
 */

(function () {
	'use strict';

	/**
	 * API endpoints the template uses. `null` means the API is not ported yet,
	 * and the template skips that feature (CLAUDE.md lists what's ported).
	 * Old URLs: status -> /api/status, me -> /api/auth/me,
	 * login -> /api/auth/login, logout -> /api/auth/logout,
	 * userConfig -> /api/user/config.
	 */
	const ENDPOINTS = {
		status: null,
		me: null,
		login: null,
		logout: null,
		userConfig: null,
	};

	const DEFAULT_AVATAR = 'https://cdn.discordapp.com/embed/avatars/0.png';

	let currentUser = null;
	let userPromise = null;

	const isLocal = window.location.hostname === 'localhost' ||
		window.location.hostname === '127.0.0.1' ||
		window.location.hostname.endsWith('.localhost');

	/**
	 * On localhost, log every fetch and every loaded or failed asset to the
	 * console.
	 */
	function setupApiDebugLogger() {
		if (!isLocal || window.__apiDebugLoggerInitialized) return;
		window.__apiDebugLoggerInitialized = true;

		const originalFetch = window.fetch;
		window.fetch = async function (...args) {
			const [resource, config] = args;
			const method = (config && config.method) ? config.method.toUpperCase() : 'GET';
			const url = typeof resource === 'string' ? resource : (resource ? resource.url : '');
			const isApi = /^\/v\d+\//.test(url) || url.includes('/v1/');
			const tagPrefix = isApi ? '[API Debug - Client]' : '[Web Debug - Client]';
			const tagColor = isApi ? '#7bd0ff' : '#a5b4fc';

			console.log(
				`%c${tagPrefix}%c Calling: %c${method} ${url}`,
				`background: #171f33; color: ${tagColor}; font-weight: bold; padding: 2px 4px; border-radius: 4px;`,
				'',
				'color: #cabeff; font-weight: 600;',
				config || {}
			);

			try {
				const response = await originalFetch.apply(this, args);
				const statusStyle = response.ok
					? 'color: #85e89d; font-weight: bold;'
					: 'color: #f85149; font-weight: bold;';

				if (!response.ok) {
					console.warn(
						`%c[Invalid Debug - Client]%c ${tagPrefix} %c${method} ${url}%c failed with %c${response.status} ${response.statusText}`,
						'background: #3b1818; color: #ff7b72; font-weight: bold; padding: 2px 4px; border-radius: 4px;',
						'',
						'color: #cabeff; font-weight: 600;',
						'',
						statusStyle
					);
				} else {
					console.log(
						`%c${tagPrefix}%c Response for %c${method} ${url}%c: %c${response.status} ${response.statusText}`,
						`background: #171f33; color: ${tagColor}; font-weight: bold; padding: 2px 4px; border-radius: 4px;`,
						'',
						'color: #cabeff;',
						'',
						statusStyle
					);
				}
				return response;
			} catch (err) {
				console.warn(
					`%c[Invalid Debug - Client]%c Network error calling %c${method} ${url}%c:`,
					'background: #3b1818; color: #ff7b72; font-weight: bold; padding: 2px 4px; border-radius: 4px;',
					'',
					'color: #cabeff;',
					'',
					err
				);
				throw err;
			}
		};

		// Static resources (CSS, images, scripts, fonts); fetches are logged above.
		if (typeof window.PerformanceObserver !== 'undefined') {
			try {
				const resourceObserver = new PerformanceObserver((list) => {
					for (const entry of list.getEntries()) {
						if (entry.initiatorType === 'fetch' || entry.initiatorType === 'xmlhttprequest') {
							continue;
						}
						const type = (entry.initiatorType || 'other').toUpperCase();
						console.log(
							`%c[Asset Debug - Client]%c Loaded (%c${type}%c): %c${entry.name}`,
							'background: #171f33; color: #85e89d; font-weight: bold; padding: 2px 4px; border-radius: 4px;',
							'',
							'color: #eec200; font-weight: bold;',
							'',
							'color: #7bd0ff;'
						);
					}
				});
				resourceObserver.observe({ entryTypes: ['resource'] });
			} catch (obsErr) {
				// Resource timing is not supported; skip it.
			}
		}

		// Images, stylesheets, and scripts that failed to load.
		window.addEventListener('error', (event) => {
			const target = event.target;
			if (target && (target.tagName === 'IMG' || target.tagName === 'LINK' || target.tagName === 'SCRIPT')) {
				const assetUrl = target.src || target.href || '';
				console.warn(
					`%c[Invalid Asset - Client]%c 404/Failed to load %c<${target.tagName}>%c %c${assetUrl}`,
					'background: #3b1818; color: #ff7b72; font-weight: bold; padding: 2px 4px; border-radius: 4px;',
					'',
					'color: #eec200; font-weight: bold;',
					'',
					'color: #7bd0ff;'
				);
			}
		}, true);
	}

	// Start the logger right away so the page's first fetches are logged too.
	setupApiDebugLogger();

	/**
	 * The signed-in user, or null. Fetched once and shared.
	 */
	function getUser() {
		if (!userPromise) {
			userPromise = (async () => {
				if (!ENDPOINTS.me) return null;
				try {
					const res = await fetch(ENDPOINTS.me);
					if (!res.ok) return null;
					const data = await res.json();
					return (data && data.authenticated && data.user) ? data.user : null;
				} catch (e) {
					console.warn('[PageTemplate] Auth verification check error:', e);
					return null;
				}
			})().then((user) => {
				currentUser = user;
				return user;
			});
		}
		return userPromise;
	}

	window.PageTemplate = {
		endpoints: ENDPOINTS,
		defaultAvatar: DEFAULT_AVATAR,
		isLocal,
		getUser,
	};

	function init() {
		setupAvatarFallbacks();
		setupLocalLinks();
		setupProfileModal();
		renderAccounts();
		hideLoadingOverlay();
	}

	/**
	 * Show Discord's default avatar when an avatar image fails to load
	 * (replaces the old inline onerror attributes).
	 */
	function setupAvatarFallbacks() {
		document.addEventListener('error', (event) => {
			const img = event.target;
			if (!img || img.tagName !== 'IMG') return;
			const isAvatar = img.id === 'botAvatar' || img.id === 'modalAvatar' || img.classList.contains('user-avatar');
			if (isAvatar && img.src !== DEFAULT_AVATAR) {
				img.src = DEFAULT_AVATAR;
			}
		}, true);
	}

	/**
	 * When testing locally, links to furred.site and its subdomains in the
	 * navbar, sidebar, and footer go to the local server instead
	 * (https://bot.furred.site/x -> http://bot.localhost:3000/x).
	 */
	function setupLocalLinks() {
		if (!isLocal) return;
		const port = window.location.port ? `:${window.location.port}` : '';
		document.querySelectorAll('#topNavbar a[href], #sidebar a[href], #siteFooter a[href]').forEach((link) => {
			let url;
			try {
				url = new URL(link.href);
			} catch (e) {
				return;
			}
			if (url.protocol !== 'https:' || !(url.hostname === 'furred.site' || url.hostname.endsWith('.furred.site'))) return;
			const sub = url.hostname === 'furred.site' ? '' : url.hostname.slice(0, -'.furred.site'.length);
			const localHost = sub ? `${sub}.localhost` : 'localhost';
			link.href = `http://${localHost}${port}${url.pathname}${url.search}${url.hash}`;
		});
	}

	function avatarUrlFor(user, size) {
		return user.avatarUrl || `https://cdn.discordapp.com/avatars/${encodeURIComponent(user.userId)}/${encodeURIComponent(user.avatar)}.png?size=${size}`;
	}

	/**
	 * Fills every [data-account] element (top navbar and/or sidebar) with the
	 * user card when signed in, else a "Login with Discord" button. The button
	 * is disabled until login is ported.
	 */
	async function renderAccounts() {
		const containers = document.querySelectorAll('[data-account]');
		if (containers.length === 0) return;
		containers.forEach(renderLoginButton);

		const user = await getUser();
		if (user) {
			containers.forEach((container) => renderUserCard(container, user));
		}
	}

	function renderUserCard(container, user) {
		const displayRankName = (user.displayRank || user.rank || (user.isAdmin ? 'Admin' : 'Member')).toUpperCase();

		const card = document.createElement('div');
		card.className = 'user-card';
		card.style.cursor = 'pointer';
		card.title = 'Profile Settings';
		card.tabIndex = 0;
		card.setAttribute('role', 'button');

		const details = document.createElement('div');
		details.className = 'user-details';

		const avatar = document.createElement('img');
		avatar.className = 'user-avatar';
		avatar.alt = 'Avatar';
		avatar.src = avatarUrlFor(user, 64);

		const info = document.createElement('div');
		info.className = 'user-info';
		const name = document.createElement('span');
		name.className = 'user-name';
		name.textContent = user.username || 'User';
		const rank = document.createElement('span');
		rank.className = 'rank-soft-text';
		rank.dataset.userRank = '';
		rank.textContent = displayRankName;
		info.append(name, rank);
		details.append(avatar, info);
		card.append(details);

		if (ENDPOINTS.logout) {
			const logout = document.createElement('a');
			logout.href = ENDPOINTS.logout;
			logout.className = 'logout-btn';
			logout.title = 'Logout';
			logout.innerHTML = '<span class="material-symbols-outlined">logout</span>';
			logout.addEventListener('click', (event) => event.stopPropagation());
			card.append(logout);
		}

		card.addEventListener('click', () => window.toggleProfileModal(true));
		card.addEventListener('keydown', (event) => {
			if (event.key === 'Enter' || event.key === ' ') {
				event.preventDefault();
				window.toggleProfileModal(true);
			}
		});

		container.replaceChildren(card);
	}

	function renderLoginButton(container) {
		container.innerHTML = `
			<a class="login-btn" title="Login with Discord">
				<svg viewBox="0 0 127.14 96.36" class="login-btn-icon" aria-hidden="true">
					<path fill="currentColor" d="M107.7,8.07A105.15,105.15,0,0,0,81.47,0a72.06,72.06,0,0,0-3.36,6.83A97.68,97.68,0,0,0,49,6.83,72.37,72.37,0,0,0,45.64,0,105.89,105.89,0,0,0,19.39,8.09C2.79,32.65-1.71,56.6.54,80.21h0A105.73,105.73,0,0,0,32.71,96.36,77.7,77.7,0,0,0,39.6,85.25a68.42,68.42,0,0,1-10.85-5.18c.91-.66,1.8-1.34,2.66-2a75.57,75.57,0,0,0,64.32,0c.87.71,1.76,1.39,2.66,2a68.68,68.68,0,0,1-10.87,5.19,77,77,0,0,0,6.89,11.1A105.25,105.25,0,0,0,126.6,80.22h0C129.24,52.84,122.09,29.11,107.7,8.07ZM42.45,65.69C36.18,65.69,31,60,31,53s5-12.74,11.43-12.74S54,45.91,53.89,53,48.84,65.69,42.45,65.69Zm42.24,0C78.41,65.69,73.25,60,73.25,53s5-12.74,11.44-12.74S96.23,45.91,96.12,53,91.08,65.69,84.69,65.69Z"/>
				</svg>
				<span>Login with Discord</span>
			</a>
		`;
		const button = container.querySelector('.login-btn');
		if (ENDPOINTS.login) {
			button.href = ENDPOINTS.login;
		} else {
			button.setAttribute('aria-disabled', 'true');
			button.title = "Login isn't available yet";
		}
	}

	function hideLoadingOverlay() {
		const overlay = document.getElementById('loadingOverlay');
		if (overlay) {
			setTimeout(() => {
				overlay.classList.add('hidden');
			}, 200);
		}
	}

	// ----- Profile settings modal -----

	// The rank dropdown made by CustomModal.createDropdown.
	window.modalRankDropdownInstance = null;

	/**
	 * Opens or closes the profile settings modal. Pages may call it too.
	 */
	window.toggleProfileModal = function (show) {
		const modal = document.getElementById('profileModal');
		if (!modal) return;
		if (!show) {
			modal.classList.remove('active');
			if (window.modalRankDropdownInstance) {
				window.modalRankDropdownInstance.close();
			}
			return;
		}

		modal.classList.add('active');
		if (!currentUser) return;

		const avatarEl = document.getElementById('modalAvatar');
		const usernameEl = document.getElementById('modalUsername');
		const rankTextEl = document.getElementById('modalRankText');
		const rankDropdownContainer = document.getElementById('modalRankDropdown');

		if (avatarEl) avatarEl.src = avatarUrlFor(currentUser, 128);
		if (usernameEl) usernameEl.textContent = currentUser.username;

		const displayRank = currentUser.displayRank || currentUser.rank || 'MEMBER';
		if (rankTextEl) rankTextEl.textContent = displayRank.toUpperCase();

		const rankOptions = (currentUser.eligibleRanks && currentUser.eligibleRanks.length > 0)
			? currentUser.eligibleRanks.map((rank) => ({ label: rank.toUpperCase(), value: rank }))
			: [{ label: 'Default / None', value: '' }];

		if (rankDropdownContainer && window.CustomModal && typeof window.CustomModal.createDropdown === 'function') {
			window.modalRankDropdownInstance = window.CustomModal.createDropdown(rankDropdownContainer, {
				options: rankOptions,
				defaultValue: currentUser.displayRank || '',
				placeholder: 'Choose display rank...',
				hiddenInputId: 'rankSelect',
				onChange: (chosenRank) => {
					if (rankTextEl) {
						rankTextEl.textContent = (chosenRank ? chosenRank : 'DEFAULT').toUpperCase();
					}
				}
			});
		}
	};

	/**
	 * Saves the chosen display rank, then closes the modal.
	 */
	window.saveProfileSettings = async function () {
		const rankSelect = document.getElementById('rankSelect');
		const chosenRank = window.modalRankDropdownInstance
			? window.modalRankDropdownInstance.getValue()
			: (rankSelect ? rankSelect.value : '');

		if (ENDPOINTS.userConfig) {
			try {
				const res = await fetch(ENDPOINTS.userConfig, {
					method: 'POST',
					headers: { 'Content-Type': 'application/json' },
					body: JSON.stringify({ displayRank: chosenRank })
				});
				if (res.ok) {
					const rankName = (chosenRank || 'MEMBER').toUpperCase();
					if (currentUser) {
						currentUser.displayRank = chosenRank;
						currentUser.rank = rankName;
						currentUser.rankText = rankName;
						document.querySelectorAll('[data-user-rank]').forEach((el) => {
							el.textContent = rankName;
						});
					}
					if (window.CustomModal && typeof window.CustomModal.toast === 'function') {
						window.CustomModal.toast('Profile display rank updated!', { type: 'success' });
					}
				}
			} catch (e) {
				console.warn('[PageTemplate] Error updating display rank:', e);
			}
		}
		window.toggleProfileModal(false);
	};

	/**
	 * Buttons and backdrop of the modal (replaces the old inline onclick
	 * attributes).
	 */
	function setupProfileModal() {
		const modal = document.getElementById('profileModal');
		if (!modal) return;

		modal.addEventListener('click', (event) => {
			if (event.target === modal) window.toggleProfileModal(false);
		});

		const closeBtn = document.getElementById('profileModalClose');
		if (closeBtn) {
			closeBtn.addEventListener('click', () => window.toggleProfileModal(false));
			closeBtn.addEventListener('keydown', (event) => {
				if (event.key === 'Enter' || event.key === ' ') {
					event.preventDefault();
					window.toggleProfileModal(false);
				}
			});
		}

		const cancelBtn = document.getElementById('profileModalCancel');
		if (cancelBtn) cancelBtn.addEventListener('click', () => window.toggleProfileModal(false));

		const saveBtn = document.getElementById('profileModalSave');
		if (saveBtn) saveBtn.addEventListener('click', () => window.saveProfileSettings());

		document.addEventListener('keydown', (event) => {
			if (event.key === 'Escape' && modal.classList.contains('active')) {
				window.toggleProfileModal(false);
			}
		});
	}

	if (document.readyState === 'loading') {
		document.addEventListener('DOMContentLoaded', init);
	} else {
		init();
	}
})();
