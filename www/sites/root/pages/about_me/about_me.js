// Controller for about_me.html (furred.site).
// Fills in the live profile, Spotify, activities, clock, timeline and calendar
// from /v1/root/presence/owner and /v1/root/about_me/events, and plays the
// entrance intro and scroll reveal animations (about_me.css).

const prefersReducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)').matches;

// Hide [data-reveal] elements until they scroll into view. Set before the
// first paint after this script so they never flash in.
if (!prefersReducedMotion && 'IntersectionObserver' in window) {
	document.body.classList.add('reveal-ready');
}

// Setup link buttons based on local/production domains
const isLocal = window.location.hostname === 'localhost' || window.location.hostname === '127.0.0.1' || window.location.hostname.endsWith('.localhost');
const apiBaseUrl = isLocal ? '' : 'https://api.furred.site';
const botSiteUrl = isLocal ? `http://bot.localhost:${window.location.port}` : 'https://bot.furred.site';

document.getElementById('botSiteLink').href = botSiteUrl;
document.getElementById('botLevelCardLink').href = botSiteUrl;
document.getElementById('discordBotCTA').href = botSiteUrl;

const footerMainSiteLink = document.getElementById('footerMainSiteLink');
const mainSiteUrl = isLocal ? `http://localhost:${window.location.port}` : 'https://furred.site';
if (footerMainSiteLink) footerMainSiteLink.href = mainSiteUrl;

// Listen to scroll to apply scrolled state to header
window.addEventListener('scroll', () => {
	const header = document.getElementById('navHeader');
	if (window.scrollY > 40) {
		header.classList.add('scrolled');
	} else {
		header.classList.remove('scrolled');
	}
});

// Helper to get time parts in UTC+7 (Asia/Bangkok timezone)
function getUTC7TimeParts() {
	const now = new Date();
	const formatter = new Intl.DateTimeFormat('en-US', {
		timeZone: 'Asia/Bangkok',
		hour12: false,
		year: 'numeric',
		month: 'numeric',
		day: 'numeric',
		hour: 'numeric',
		minute: 'numeric',
		second: 'numeric',
		weekday: 'short'
	});
	const parts = {};
	formatter.formatToParts(now).forEach(p => {
		parts[p.type] = p.value;
	});

	const dayOfWeekMap = { 'Sun': 0, 'Mon': 1, 'Tue': 2, 'Wed': 3, 'Thu': 4, 'Fri': 5, 'Sat': 6 };
	return {
		hour: parseInt(parts.hour, 10),
		minute: parseInt(parts.minute, 10),
		dayOfWeek: dayOfWeekMap[parts.weekday] ?? 0,
		now
	};
}

// Dynamic UTC+7 clock updating routine
function updateClock() {
	const timeLabel = document.getElementById('localClockTime');
	const dateLabel = document.getElementById('calendarDateStr');

	const { hour, minute, dayOfWeek, now } = getUTC7TimeParts();

	// Format Clock Time
	const ampm = hour >= 12 ? 'PM' : 'AM';
	let displayHrs = hour % 12;
	displayHrs = displayHrs ? displayHrs : 12; // 0 should be 12
	const formattedHrs = displayHrs < 10 ? '0' + displayHrs : displayHrs;
	const formattedMns = minute < 10 ? '0' + minute : minute;
	timeLabel.innerHTML = `${formattedHrs}:${formattedMns} <span>${ampm}</span>`;

	// Format Calendar Date String in UTC+7
	const options = { timeZone: 'Asia/Bangkok', weekday: 'long', year: 'numeric', month: 'long', day: 'numeric' };
	dateLabel.textContent = now.toLocaleDateString('en-US', options);

	// Color the date label according to UTC+7 day of the week
	const dayColors = {
		0: '#ef4444', // Sun: Red
		1: '#eab308', // Mon: Yellow
		2: '#f97316', // Tue: Orange
		3: '#22c55e', // Wed: Green
		4: '#06b6d4', // Thu: Cyan
		5: '#3b82f6', // Fri: Blue
		6: '#8b5cf6'  // Sat: Violet
	};
	dateLabel.style.color = dayColors[dayOfWeek] || 'var(--text-secondary)';
}

let allEvents = {}; // Dynamic events dictionary loaded from API
let selectedDateStr = null;

function formatDateToKey(date) {
	const year = date.getFullYear();
	const month = String(date.getMonth() + 1).padStart(2, '0');
	const day = String(date.getDate()).padStart(2, '0');
	return `${year}-${month}-${day}`;
}

async function loadCalendarEvents() {
	try {
		const res = await fetch(`${apiBaseUrl}/v1/root/about_me/events`);
		if (res.ok) {
			allEvents = await res.json();
			fillCalendar();
			if (selectedDateStr) {
				showEventsForDate(selectedDateStr);
			}
		}
	} catch (e) {
		console.error('Failed to load events:', e);
	}
}

// Fill 4-row calendar (previous week to 2 weeks in future)
function fillCalendar() {
	const grid = document.getElementById('calendarGrid');
	const now = new Date();
	const todayKey = formatDateToKey(now);

	const currentDayOfWeek = now.getDay();
	const startOfWeek = new Date(now.getFullYear(), now.getMonth(), now.getDate() - currentDayOfWeek);
	const startOfPrevWeek = new Date(startOfWeek.getFullYear(), startOfWeek.getMonth(), startOfWeek.getDate() - 7);

	// Clear previous days (leaving headers)
	const headersCount = 7;
	while (grid.children.length > headersCount) {
		grid.removeChild(grid.lastChild);
	}

	// Generate 28 days (4 rows of 7 columns)
	for (let i = 0; i < 28; i++) {
		const cellDate = new Date(startOfPrevWeek.getFullYear(), startOfPrevWeek.getMonth(), startOfPrevWeek.getDate() + i);
		const dateKey = formatDateToKey(cellDate);
		const dayOfWeek = cellDate.getDay();

		const dayDiv = document.createElement('div');
		dayDiv.className = 'calendar-day-cell';
		dayDiv.style.cursor = 'pointer';
		dayDiv.textContent = cellDate.getDate();

		// Highlight active day
		if (dateKey === todayKey) {
			dayDiv.classList.add('active-day');
		}

		// Apply other month dimming
		if (cellDate.getMonth() !== now.getMonth()) {
			dayDiv.classList.add('other-month');
		}

		// Highlight if it has events scheduled
		if (allEvents[dateKey] && allEvents[dateKey].length > 0) {
			dayDiv.style.boxShadow = 'inset 0 0 0 2px var(--accent-primary)';
		}

		// Highlight selected cell
		if (dateKey === selectedDateStr) {
			dayDiv.style.border = '2px solid #ffffff';
		}

		dayDiv.addEventListener('click', () => {
			selectedDateStr = dateKey;
			showEventsForDate(dateKey);
			fillCalendar();
		});

		grid.appendChild(dayDiv);
	}
}

function showEventsForDate(dateKey) {
	const parts = dateKey.split('-');
	const date = new Date(parts[0], parts[1] - 1, parts[2]);

	const options = { weekday: 'long', year: 'numeric', month: 'long', day: 'numeric' };
	document.getElementById('viewerSelectedDate').textContent = date.toLocaleDateString('en-US', options);

	const list = document.getElementById('viewerEventsList');
	list.innerHTML = '';

	const events = allEvents[dateKey] || [];
	if (events.length === 0) {
		list.innerHTML = '<p class="text-secondary text-body-md" style="font-size: 0.85rem; font-style: italic;">No events scheduled for this day.</p>';
	} else {
		events.forEach(evt => {
			const div = document.createElement('div');
			div.style.background = 'rgba(255, 255, 255, 0.03)';
			div.style.padding = '0.5rem 0.75rem';
			div.style.borderRadius = '8px';
			div.style.borderLeft = '3px solid var(--accent-primary)';
			div.style.fontSize = '0.88rem';
			div.style.color = 'var(--text-primary)';
			div.textContent = evt;
			list.appendChild(div);
		});
	}

	document.getElementById('calendarEventsViewer').style.display = 'block';
}

document.getElementById('closeViewerBtn').addEventListener('click', () => {
	document.getElementById('calendarEventsViewer').style.display = 'none';
	selectedDateStr = null;
	fillCalendar();
});

// Generate the 24 hour timeline blocks
function renderTimeline() {
	const bar = document.getElementById('timeline24hBar');
	bar.innerHTML = '';
	for (let hour = 0; hour < 24; hour++) {
		const block = document.createElement('div');
		block.className = 'timeline-hour-block';
		block.id = `hour-block-${hour}`;

		// Sleep hours: 12 AM to 6 AM (hours 0-5) and 11 PM to 12 AM (hour 23)
		if ((hour >= 0 && hour <= 5) || hour === 23) {
			block.classList.add('sleep-hour');
		}
		bar.appendChild(block);
	}
}

// Update timeline current marker
function updateTimelineMarker() {
	const { hour: currentHour } = getUTC7TimeParts();

	// Clear all highlights
	document.querySelectorAll('.timeline-hour-block').forEach(b => b.classList.remove('current-hour'));

	// Highlight current hour
	const currentBlock = document.getElementById(`hour-block-${currentHour}`);
	if (currentBlock) {
		currentBlock.classList.add('current-hour');
	}

	// Update timeline status desc
	const descText = document.getElementById('timelineStatusText');
	const descIcon = document.getElementById('timelineStatusIcon');
	if ((currentHour >= 0 && currentHour <= 5) || currentHour === 23) {
		descText.textContent = 'Resting (Sleep mode)';
		descIcon.textContent = 'bedtime';
		descIcon.style.color = 'var(--text-muted)';
	} else {
		descText.textContent = 'Active (Awake)';
		descIcon.textContent = 'wb_sunny';
		descIcon.style.color = '#eab308'; // Yellow
	}
}

// Initialize clock, calendars, and timeline
renderTimeline();
updateClock();
loadCalendarEvents();
updateTimelineMarker();
setInterval(() => {
	updateClock();
	updateTimelineMarker();
}, 1000);

// Spotify timers
let spotifyStartMs = 0;
let spotifyEndMs = 0;
let spotifyTimer = null;

function formatDuration(ms) {
	if (isNaN(ms) || ms < 0) return '0:00';
	const secs = Math.floor(ms / 1000);
	const mins = Math.floor(secs / 60);
	const rem = secs % 60;
	return `${mins}:${rem < 10 ? '0' : ''}${rem}`;
}

function tickSpotifyPlayer() {
	if (spotifyTimer) clearInterval(spotifyTimer);

	const fill = document.getElementById('spotifyTimelineFill');
	const elapsedLabel = document.getElementById('spotifyElapsedLabel');
	const art = document.querySelector('.ethereal-spotify-art img');

	art.classList.add('playing');

	spotifyTimer = setInterval(() => {
		const now = Date.now();
		if (now >= spotifyEndMs) {
			clearInterval(spotifyTimer);
			fill.style.width = '100%';
			elapsedLabel.textContent = formatDuration(spotifyEndMs - spotifyStartMs);
			art.classList.remove('playing');
			return;
		}

		const elapsed = now - spotifyStartMs;
		const total = spotifyEndMs - spotifyStartMs;
		const pct = Math.max(0, Math.min(100, (elapsed / total) * 100));

		fill.style.width = `${pct}%`;
		elapsedLabel.textContent = formatDuration(elapsed);
	}, 1000);
}

// ---------------------------------------------------------------------------
// Bio: owner-written HTML, rebuilt from an allowlist.
// The bio is parsed in an inert document (nothing in it runs or loads), then
// copied into new elements of this page: only the tags in BIO_TAGS, only the
// attributes they list, and only http(s) links and images. Nothing is ever
// turned back into an HTML string, so markup that parses differently the
// second time (mutation XSS) cannot slip through.

const XHTML_NAMESPACE = 'http://www.w3.org/1999/xhtml';
// Tag -> the attributes it keeps besides `class` and `title`.
const BIO_TAGS = {
	a: ['href'], img: ['src', 'alt'], br: [],
	b: [], strong: [], i: [], em: [], u: [], s: [], del: [], small: [], sub: [], sup: [],
	code: [], pre: [], p: [], span: [], div: [], blockquote: [], ul: [], ol: [], li: [],
	h1: [], h2: [], h3: [],
};
// Dropped together with everything inside them. Any other tag that isn't in
// BIO_TAGS is left out, but its text and allowed children are kept.
const BIO_DROPPED_TAGS = new Set([
	'script', 'style', 'template', 'noscript', 'noembed', 'noframes', 'iframe', 'frame', 'frameset',
	'object', 'embed', 'applet', 'svg', 'math', 'textarea', 'select', 'option', 'button', 'input',
	'form', 'title', 'head', 'meta', 'link', 'base', 'xmp', 'plaintext', 'audio', 'video', 'canvas',
]);

// The URL as an absolute http(s) link, or null for anything else
// (javascript:, data:, ...), however it is written.
function safeBioUrl(value) {
	try {
		const url = new URL(value, window.location.href);
		return url.protocol === 'https:' || url.protocol === 'http:' ? url.href : null;
	} catch {
		return null;
	}
}

function copyBioNodes(from, to) {
	for (const node of from.childNodes) {
		if (node.nodeType === Node.TEXT_NODE) {
			to.append(node.data);
			continue;
		}
		if (node.nodeType !== Node.ELEMENT_NODE || node.namespaceURI !== XHTML_NAMESPACE) continue;
		const tag = node.localName;
		if (BIO_DROPPED_TAGS.has(tag)) continue;
		const allowed = BIO_TAGS[tag];
		if (!allowed) {
			copyBioNodes(node, to);
			continue;
		}

		const element = document.createElement(tag);
		const classes = (node.getAttribute('class') || '').split(/\s+/).filter(name => /^[\w-]+$/.test(name));
		if (classes.length) element.className = classes.join(' ');
		if (node.hasAttribute('title')) element.title = node.getAttribute('title');
		for (const attribute of allowed) {
			const value = node.getAttribute(attribute);
			if (value === null) continue;
			if (attribute === 'href' || attribute === 'src') {
				const url = safeBioUrl(value);
				if (url) element.setAttribute(attribute, url);
			} else {
				element.setAttribute(attribute, value);
			}
		}
		if (tag === 'a') {
			element.target = '_blank';
			element.rel = 'noopener noreferrer nofollow';
		}
		if (tag !== 'img' && tag !== 'br') copyBioNodes(node, element);
		to.append(element);
	}
}

// Builds the bio as a DocumentFragment. Entities are decoded first and line
// breaks become <br>, as the old page did.
function buildBio(source) {
	const fragment = document.createDocumentFragment();
	if (!source) return fragment;

	// A textarea's content is plain text, so this only decodes entities.
	const textarea = document.createElement('textarea');
	textarea.innerHTML = source;
	const markup = textarea.value.replace(/\n/g, '<br>');

	const parsed = new DOMParser().parseFromString(markup, 'text/html');
	copyBioNodes(parsed.body, fragment);
	return fragment;
}

// The presence API HTML-escapes Discord text; decode it for textContent.
function decodeEntities(text) {
	if (!text || !/&(?:#\d+|#x[\da-f]+|[a-z]+);/i.test(text)) return text || '';
	const textarea = document.createElement('textarea');
	textarea.innerHTML = text;
	return textarea.value;
}

// Profile theme colours -> CSS variables on the popout (only valid colours).
const themeVariables = {
	primaryColor: '--pf-primary',
	secondaryColor: '--pf-secondary',
	overlayColor: '--pf-overlay',
	buttonColor: '--pf-button',
};

function applyProfileTheme(theme) {
	if (!theme || !window.CSS || !CSS.supports) return;
	const card = document.getElementById('profileCard');
	for (const [key, variable] of Object.entries(themeVariables)) {
		const value = decodeEntities(theme[key]);
		if (value && CSS.supports('color', value)) {
			card.style.setProperty(variable, value);
		}
	}
}

// Fetch and update status
async function fetchPresence() {
	try {
		const response = await fetch(`${apiBaseUrl}/v1/root/presence/owner`);
		if (!response.ok) throw new Error('API request failed');
		const data = await response.json();

		// 1. Update Profile Banner and Avatar
		const banner = document.getElementById('discordBanner');
		if (data.user.bannerUrl) {
			banner.style.backgroundImage = `url('${data.user.bannerUrl}')`;
		} else if (data.user.accentColor) {
			const decColor = parseInt(data.user.accentColor);
			if (!isNaN(decColor)) {
				const hex = '#' + decColor.toString(16).padStart(6, '0');
				banner.style.backgroundColor = hex;
				banner.style.backgroundImage = 'none';
			}
		}

		if (data.user.avatarUrl) {
			document.getElementById('discordAvatarImg').src = data.user.avatarUrl;
		}

		if (data.user.id) {
			document.getElementById('discordProfileLink').href = `https://discord.com/users/${encodeURIComponent(data.user.id)}`;
		}
		applyProfileTheme(data.user.theme);

		// Update Profile Identity Names
		document.getElementById('discordDisplayName').textContent = decodeEntities(data.user.globalName || data.user.username);
		document.getElementById('discordUsername').textContent = decodeEntities(data.user.username);
		const pronouns = decodeEntities(data.user.pronouns);
		document.getElementById('discordPronouns').textContent = pronouns;
		document.getElementById('discordPronounsDot').hidden = !pronouns;

		// Status dot on the avatar
		const statusLabels = { online: 'Online', idle: 'Idle', dnd: 'Do Not Disturb', offline: 'Offline' };
		const statusBadge = document.getElementById('discordStatusBadge');
		statusBadge.className = `pf-status ${data.status}`;
		statusBadge.title = statusLabels[data.status] || 'Offline';

		// Render Custom Status Cloud Bubble
		const customBubble = document.getElementById('discordCustomStatusBubble');
		if (data.customStatus && (data.customStatus.text || data.customStatus.emoji)) {
			let bubbleContent = '';
			if (data.customStatus.emoji) {
				if (data.customStatus.emoji.url) {
					bubbleContent += `<img src="${data.customStatus.emoji.url}" alt="${data.customStatus.emoji.name || ''}" class="status-emoji"> `;
				} else if (data.customStatus.emoji.name) {
					bubbleContent += `<span class="status-emoji-text">${data.customStatus.emoji.name}</span> `;
				}
			}
			if (data.customStatus.text) {
				// Create a temp element to safely escape text while preserving emojis and special chars
				const tempSpan = document.createElement('span');
				tempSpan.textContent = data.customStatus.text;
				bubbleContent += tempSpan.innerHTML;
			}
			customBubble.innerHTML = bubbleContent;
			customBubble.style.display = 'flex';
		} else {
			customBubble.style.display = 'none';
		}

		// Reset all status pills in the indicator panel
		document.querySelectorAll('.pf-status-pill').forEach(pill => pill.classList.remove('active'));
		const activePill = document.getElementById(`statusPill-${data.status}`);
		if (activePill) activePill.classList.add('active');

		// Update Status Description
		const statusDesc = document.getElementById('discordStatusDesc');
		const statusDescriptions = {
			online: "avaliable: in front of pc & can instantly dm back, actively on my server and some other server",
			idle: "away: might be afk or take a short nap but will respond dm once me back online",
			dnd: "focusing: busy or not in mood",
			offline: "is outside or not open pc or a long sleep, dms and pings will not be seen or responded until me awake"
		};
		statusDesc.textContent = statusDescriptions[data.status] || "Offline status description.";

		// Badges and Clan server tag rendering
		const badgesContainer = document.getElementById('discordBadgesContainer');
		badgesContainer.innerHTML = '';
		let hasBadges = false;

		if (data.user.badges && data.user.badges.length > 0) {
			data.user.badges.forEach(b => {
				const img = document.createElement('img');
				img.src = b.icon;
				img.className = 'discord-badge-icon';
				img.title = b.title;
				badgesContainer.appendChild(img);
			});
			hasBadges = true;
		}

		if (data.user.clan && data.user.clan.tag) {
			// Add divider if has badges
			if (hasBadges) {
				const divider = document.createElement('div');
				divider.className = 'pf-badge-divider';
				badgesContainer.appendChild(divider);
			}

			const clanTag = decodeEntities(data.user.clan.tag);
			const clanSpan = document.createElement('span');
			clanSpan.className = 'pf-clan';
			clanSpan.title = `Server Tag: ${clanTag}`;
			if (data.user.clan.badge) {
				const clanImg = document.createElement('img');
				clanImg.src = data.user.clan.badge;
				clanImg.alt = '';
				clanSpan.appendChild(clanImg);
			}
			const clanText = document.createElement('span');
			clanText.textContent = clanTag;
			clanSpan.appendChild(clanText);
			badgesContainer.appendChild(clanSpan);
			hasBadges = true;
		}

		badgesContainer.style.display = hasBadges ? 'flex' : 'none';

		// Bio / About Me Section
		const bioSection = document.getElementById('aboutMeSection');
		const bioTextEl = document.getElementById('discordBioText');
		const bioSource = (data.user.bio || '').trim();
		// Only touch the DOM when the bio changed, so emoji images don't reload every poll
		if (bioTextEl.dataset.source !== bioSource) {
			bioTextEl.dataset.source = bioSource;
			const bio = buildBio(bioSource);
			bioTextEl.replaceChildren(bio.cloneNode(true));
			document.getElementById('popoutBioText').replaceChildren(bio);
		}
		bioSection.style.display = bioSource ? 'flex' : 'none';
		document.getElementById('popoutBio').hidden = !bioSource;

		// Level widget
		const levelVal = data.level ? data.level.level : 0;
		document.getElementById('discordWidgetTitle').textContent = `Level: ${levelVal}`;

		// 2. Process Spotify
		const spotifyPanel = document.getElementById('spotifyPanel');
		if (data.spotify) {
			document.getElementById('spotifySongTitle').textContent = data.spotify.track;
			document.getElementById('spotifySongArtist').textContent = data.spotify.artist;
			document.getElementById('spotifySongAlbum').textContent = `on ${data.spotify.album}`;
			document.getElementById('spotifyAlbumArt').src = data.spotify.albumArtUrl || '';
			document.getElementById('spotifyTotalLabel').textContent = formatDuration(data.spotify.end - data.spotify.start);

			// Sync anchors
			spotifyStartMs = Date.now() - (Date.now() - data.spotify.start);
			spotifyEndMs = data.spotify.end;

			spotifyPanel.style.display = 'flex';
			tickSpotifyPlayer();
		} else {
			spotifyPanel.style.display = 'none';
			if (spotifyTimer) {
				clearInterval(spotifyTimer);
				spotifyTimer = null;
			}
		}

		// 3. Process Activities
		const activitiesPanel = document.getElementById('activitiesPanel');
		const list = document.getElementById('activitiesList');
		list.innerHTML = '';

		if (data.activities && data.activities.length > 0) {
			data.activities.forEach(act => {
				const card = document.createElement('div');
				card.className = 'glass-card';
				card.style.padding = '1.25rem';
				card.style.display = 'flex';
				card.style.alignItems = 'center';
				card.style.justifyContent = 'space-between';

				let iconHtml = '<span class="material-symbols-outlined text-primary">sports_esports</span>';
				if (act.assets && act.assets.largeImage) {
					let src = '';
					if (act.assets.largeImage.startsWith('mp:')) {
						src = `https://media.discordapp.net/${act.assets.largeImage.replace('mp:', '')}`;
					} else if (act.assets.largeImage.startsWith('spotify:')) {
						src = `https://i.scdn.co/image/${act.assets.largeImage.replace('spotify:', '')}`;
					} else if (act.assets.largeImage.match(/^\d+$/)) {
						src = `https://cdn.discordapp.com/app-assets/${act.applicationId}/${act.assets.largeImage}.png`;
					}

					if (src) {
						iconHtml = `<img src="${src}" alt="Art" style="width: 32px; height: 32px; border-radius: 6px; object-fit: cover;">`;
					}
				}

				card.innerHTML = `
					<div style="display: flex; align-items: center; gap: 1rem;">
						<div class="ethereal-status-icon-wrapper" style="width: 44px; height: 44px;">
							${iconHtml}
						</div>
						<div>
							<p class="text-label-md" style="color: var(--accent-primary); font-size: 0.72rem; text-transform: uppercase;">${act.name}</p>
							<p class="text-body-md" style="font-weight: 700; font-size: 0.95rem;">${act.state || act.details || 'Playing'}</p>
						</div>
					</div>
					<div class="live-indicator">
						<span class="live-dot"></span>
						<span class="text-label-md" style="color: #4ade80; font-size: 0.75rem;">Active</span>
					</div>
				`;
				list.appendChild(card);
			});
			activitiesPanel.style.display = 'flex';
		} else {
			activitiesPanel.style.display = 'none';
		}

	} catch (err) {
		console.error('Failed to sync live presence data:', err);
	}
}

// ---------------------------------------------------------------------------
// Scroll reveal: [data-reveal] elements fade in as they scroll into view.
// Children of a [data-reveal-group] are staggered. Once an element's
// animation is over its data-reveal attribute is removed, so its normal
// hover transitions apply again.

let revealStarted = false;

function startScrollReveal() {
	if (revealStarted) return;
	revealStarted = true;

	const items = document.querySelectorAll('[data-reveal]');
	if (!document.body.classList.contains('reveal-ready')) {
		items.forEach(el => el.removeAttribute('data-reveal'));
		return;
	}

	document.querySelectorAll('[data-reveal-group]').forEach(group => {
		group.querySelectorAll(':scope > [data-reveal]').forEach((el, index) => {
			el.style.setProperty('--reveal-delay', `${index * 110}ms`);
		});
	});

	const observer = new IntersectionObserver(entries => {
		for (const entry of entries) {
			if (!entry.isIntersecting) continue;
			const el = entry.target;
			observer.unobserve(el);
			el.classList.add('is-revealed');
			const delay = parseFloat(el.style.getPropertyValue('--reveal-delay')) || 0;
			setTimeout(() => {
				el.removeAttribute('data-reveal');
				el.classList.remove('is-revealed');
				el.style.removeProperty('--reveal-delay');
			}, delay + 1600);
		}
	}, { threshold: 0.12, rootMargin: '0px 0px -6% 0px' });

	items.forEach(el => observer.observe(el));
}

// ---------------------------------------------------------------------------
// Entrance intro: "loading..." for 400ms (longer only while the first
// presence request is still running, up to 2s), then the profile popout fades
// in at the centre of the screen and glides to its place in the layout while
// the rest of the page appears. Any key, click, wheel or touch skips ahead.

const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));
const introSkipEvents = ['keydown', 'pointerdown', 'wheel', 'touchstart'];
const introAnimations = [];
let introSkipped = false;
let introDone = false;
let resolveIntroSkip;
const introSkipSignal = new Promise(resolve => { resolveIntroSkip = resolve; });

function skipIntro() {
	introSkipped = true;
	resolveIntroSkip();
	introAnimations.forEach(animation => animation.finish());
}

// Waits `ms`, or less if the visitor skips.
function introWait(ms) {
	return Promise.race([sleep(ms), introSkipSignal]);
}

function finishIntro() {
	if (introDone) return;
	introDone = true;
	introSkipEvents.forEach(type => window.removeEventListener(type, skipIntro));

	const body = document.body;
	body.classList.remove('intro', 'intro-running', 'intro-reveal');
	document.getElementById('profileCard').getAnimations({ subtree: true }).forEach(a => a.cancel());
	document.getElementById('introLoader')?.remove();
	startScrollReveal();
}

async function playIntro(firstLoad) {
	const body = document.body;
	const loader = document.getElementById('introLoader');
	const card = document.getElementById('profileCard');
	body.classList.add('intro-running');

	// Deep links (#socials) and reduced motion go straight to the page.
	if (prefersReducedMotion || window.location.hash || !card.animate) {
		finishIntro();
		return;
	}

	introSkipEvents.forEach(type => window.addEventListener(type, skipIntro, { passive: true }));
	if ('scrollRestoration' in history) history.scrollRestoration = 'manual';
	window.scrollTo(0, 0);

	// 1. "loading..." screen
	await Promise.all([introWait(400), Promise.race([firstLoad, introWait(2000)])]);
	if (introSkipped) return finishIntro();

	// 2. Fade the popout in at the centre of the screen, frame included
	const rect = card.getBoundingClientRect();
	const frameAbove = rect.width * 304 / 1200;
	const frameBelow = rect.width * 178 / 1200;
	const fullHeight = frameAbove + rect.height + frameBelow;
	const targetTop = Math.max(12, (window.innerHeight - fullHeight) / 2) + frameAbove;
	const centred = `translate(${window.innerWidth / 2 - (rect.left + rect.width / 2)}px, ${targetTop - rect.top}px)`;
	const smooth = 'cubic-bezier(0.2, 0.7, 0.2, 1)';

	const fadeIn = card.animate([
		{ opacity: 0, transform: `${centred} scale(0.94)`, filter: 'blur(12px)' },
		{ opacity: 1, transform: `${centred} scale(1)`, filter: 'blur(0px)' },
	], { duration: 1100, delay: 300, easing: smooth, fill: 'forwards' });
	const flourish = [
		card.querySelector('.pf-frame-back').animate(
			[{ opacity: 0, transform: 'scale(0.96)' }, { opacity: 1, transform: 'none' }],
			{ duration: 900, delay: 600, easing: 'ease-out', fill: 'backwards' }),
		card.querySelector('.pf-frame-front .pf-frame-top').animate(
			[{ opacity: 0, transform: 'translateY(-18px)' }, { opacity: 1, transform: 'none' }],
			{ duration: 900, delay: 800, easing: smooth, fill: 'backwards' }),
		card.querySelector('.pf-frame-front .pf-frame-bottom').animate(
			[{ opacity: 0, transform: 'translateX(24px)' }, { opacity: 1, transform: 'none' }],
			{ duration: 900, delay: 900, easing: smooth, fill: 'backwards' }),
	];
	// The loader fades out first, so its text never shows through the card
	const loaderOut = loader.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 300, fill: 'forwards' });
	introAnimations.push(fadeIn, ...flourish, loaderOut);

	await Promise.all([fadeIn.finished, ...flourish.map(a => a.finished)]);
	loader.remove();
	if (introSkipped) return finishIntro();
	await introWait(450);
	if (introSkipped) return finishIntro();

	// 3. Glide into place while the header and widgets come in
	body.classList.add('intro-reveal');
	startScrollReveal();
	const move = card.animate([
		{ transform: centred },
		{ transform: 'none' },
	], { duration: 1000, easing: 'cubic-bezier(0.65, 0, 0.25, 1)', fill: 'forwards' });
	introAnimations.push(move);
	await move.finished;
	finishIntro();
}

const firstPresenceLoad = fetchPresence();
setInterval(fetchPresence, 10000);
playIntro(firstPresenceLoad);
