// Controller for editor.html (furred.site).
// Shows the about-me calendar and bio from the API and sends edits back.
// The server builds the calendar, checks every change and stores it
// (src/web/api/about_me.rs, src/core/services/about_me.rs). This file only
// renders what the server returns, and checks input before sending it so
// mistakes show up at once. Limits come from the server's answers.

const isLocal = window.location.hostname === 'localhost' || window.location.hostname === '127.0.0.1' || window.location.hostname.endsWith('.localhost');
const apiBaseUrl = isLocal ? '' : 'https://api.furred.site';

// Same characters the server refuses in event text (Unicode category Cc).
const CONTROL_CHARS = /[\u0000-\u001f\u007f-\u009f]/;

const elements = {
	header: document.getElementById('navHeader'),
	calendarGrid: document.getElementById('calendarGrid'),
	calendarStatus: document.getElementById('calendarStatus'),
	selectedDateTitle: document.getElementById('selectedDateTitle'),
	editorContent: document.getElementById('editorContent'),
	noSelectionMsg: document.getElementById('noSelectionMsg'),
	eventsList: document.getElementById('eventsListContainer'),
	addEventForm: document.getElementById('addEventForm'),
	newEventInput: document.getElementById('newEventInput'),
	addEventBtn: document.getElementById('addEventBtn'),
	eventStatus: document.getElementById('eventStatus'),
	bioForm: document.getElementById('bioForm'),
	bioInput: document.getElementById('aboutMeBioInput'),
	bioCharCount: document.getElementById('bioCharCount'),
	saveBioBtn: document.getElementById('saveBioBtn'),
	bioStatus: document.getElementById('bioStatus'),
};

let calendar = null; // last answer from /v1/root/about_me/calendar
let selectedDate = null; // 'YYYY-MM-DD' of the day being edited
let maxBioChars = 0; // from /v1/root/about_me/config
let savingEvent = false;

// --- Helpers ---

// Counts characters the way the server does (code points, not UTF-16 units).
function charCount(text) {
	return [...text].length;
}

function setStatus(element, message, kind = '') {
	element.textContent = message;
	element.classList.toggle('error', kind === 'error');
	element.classList.toggle('success', kind === 'success');
}

function markInvalid(input, invalid) {
	input.setAttribute('aria-invalid', String(invalid));
}

// GET `path`, or POST `body` as JSON when given. Resolves with the JSON
// answer; rejects with an Error whose message can be shown to the user.
async function requestJson(path, body) {
	const options = body === undefined ? {} : {
		method: 'POST',
		headers: { 'Content-Type': 'application/json' },
		body: JSON.stringify(body),
	};
	let response;
	try {
		response = await fetch(`${apiBaseUrl}${path}`, options);
	} catch {
		throw new Error('Could not reach the server. Check your connection and try again.');
	}
	const data = await response.json().catch(() => null);
	if (!response.ok) {
		const error = new Error(data?.error || `The server answered with error ${response.status}.`);
		error.status = response.status;
		throw error;
	}
	if (data === null) {
		throw new Error('The server sent an answer this page cannot read.');
	}
	return data;
}

function selectedDay() {
	return calendar?.days.find(day => day.date === selectedDate) ?? null;
}

function describeCount(count) {
	if (count === 0) return 'no events';
	return count === 1 ? '1 event' : `${count} events`;
}

// --- Calendar ---

function renderCalendar() {
	elements.calendarGrid.querySelectorAll('.calendar-day-cell').forEach(cell => cell.remove());
	for (const day of calendar.days) {
		const cell = document.createElement('button');
		cell.type = 'button';
		cell.className = 'calendar-day-cell';
		cell.dataset.date = day.date;
		cell.textContent = day.day;
		cell.setAttribute('aria-label', `${day.label}, ${describeCount(day.events.length)}`);
		cell.classList.toggle('active-day', day.isToday);
		cell.classList.toggle('other-month', day.otherMonth);
		cell.classList.toggle('has-events', day.events.length > 0);
		if (day.isToday) cell.setAttribute('aria-current', 'date');
		cell.addEventListener('click', () => selectDay(day.date));
		elements.calendarGrid.appendChild(cell);
	}
	updateSelection();
}

function updateSelection() {
	elements.calendarGrid.querySelectorAll('.calendar-day-cell').forEach(cell => {
		const selected = cell.dataset.date === selectedDate;
		cell.classList.toggle('selected', selected);
		cell.setAttribute('aria-pressed', String(selected));
	});
}

function selectDay(date) {
	if (date !== selectedDate) {
		setStatus(elements.eventStatus, '');
		markInvalid(elements.newEventInput, false);
	}
	selectedDate = date;
	updateSelection();
	renderSelectedDay();
}

function renderSelectedDay() {
	const day = selectedDay();
	if (!day) selectedDate = null;
	elements.editorContent.hidden = !day;
	elements.noSelectionMsg.hidden = Boolean(day);
	elements.selectedDateTitle.textContent = day ? day.label : 'Select a Date';
	if (!day) return;

	const items = day.events.map((text, index) => {
		const item = document.createElement('div');
		item.className = 'event-item';

		const label = document.createElement('span');
		label.className = 'event-text';
		label.textContent = text;

		const deleteBtn = document.createElement('button');
		deleteBtn.type = 'button';
		deleteBtn.className = 'event-delete-btn';
		deleteBtn.disabled = savingEvent;
		deleteBtn.title = 'Delete event';
		deleteBtn.setAttribute('aria-label', `Delete event: ${text}`);
		const icon = document.createElement('span');
		icon.className = 'material-symbols-outlined';
		icon.setAttribute('aria-hidden', 'true');
		icon.textContent = 'delete';
		deleteBtn.appendChild(icon);
		deleteBtn.addEventListener('click', () => {
			sendEventChange({ action: 'delete', date: day.date, index, text }, 'Event deleted.');
		});

		item.append(label, deleteBtn);
		return item;
	});

	if (items.length === 0) {
		const empty = document.createElement('p');
		empty.className = 'editor-empty-text text-body-md';
		empty.textContent = 'No events scheduled for this day.';
		items.push(empty);
	}
	elements.eventsList.replaceChildren(...items);
}

async function loadCalendar() {
	try {
		calendar = await requestJson('/v1/root/about_me/calendar');
		setStatus(elements.calendarStatus, '');
		renderCalendar();
		renderSelectedDay();
	} catch (error) {
		setStatus(elements.calendarStatus, `Could not load the calendar: ${error.message}`, 'error');
	}
}

// Returns why the event text cannot be sent, or null when it can.
function eventTextProblem(text, day) {
	if (!day) return 'Select a day first.';
	if (text === '') return 'Type the event first.';
	if (charCount(text) > calendar.maxEventChars) {
		return `An event can be at most ${calendar.maxEventChars} characters.`;
	}
	if (CONTROL_CHARS.test(text)) {
		return 'An event cannot contain line breaks or other control characters.';
	}
	if (day.events.length >= calendar.maxEventsPerDay) {
		return `A day can hold at most ${calendar.maxEventsPerDay} events.`;
	}
	return null;
}

function setEventSaving(saving) {
	savingEvent = saving;
	elements.addEventBtn.disabled = saving;
	elements.eventsList.querySelectorAll('.event-delete-btn').forEach(btn => {
		btn.disabled = saving;
	});
}

// Sends one add or delete; the server answers with the updated calendar.
async function sendEventChange(change, successMessage) {
	if (savingEvent) return;
	setEventSaving(true);
	setStatus(elements.eventStatus, 'Saving...');
	try {
		calendar = await requestJson('/v1/root/about_me/events', change);
		if (change.action === 'add') elements.newEventInput.value = '';
		renderCalendar();
		renderSelectedDay();
		setStatus(elements.eventStatus, successMessage, 'success');
	} catch (error) {
		setStatus(elements.eventStatus, error.message, 'error');
		// The saved events changed elsewhere: show the current ones.
		if (error.status === 409) await loadCalendar();
	} finally {
		setEventSaving(false);
		if (!elements.editorContent.hidden) elements.newEventInput.focus();
	}
}

elements.addEventForm.addEventListener('submit', event => {
	event.preventDefault();
	const text = elements.newEventInput.value;
	const problem = eventTextProblem(text.trim(), selectedDay());
	markInvalid(elements.newEventInput, Boolean(problem));
	if (problem) {
		setStatus(elements.eventStatus, problem, 'error');
		elements.newEventInput.focus();
		return;
	}
	sendEventChange({ action: 'add', date: selectedDate, text }, 'Event added.');
});

elements.newEventInput.addEventListener('input', () => {
	markInvalid(elements.newEventInput, false);
});

// --- About Me text ---

function updateBioCount() {
	const count = charCount(elements.bioInput.value.trim());
	elements.bioCharCount.textContent = `${count} / ${maxBioChars}`;
	elements.bioCharCount.classList.toggle('over', count > maxBioChars);
}

async function loadBio() {
	try {
		const config = await requestJson('/v1/root/about_me/config');
		maxBioChars = config.maxBioChars;
		elements.bioInput.value = config.bio;
		// Saving stays off until the saved text is shown, so a failed load
		// cannot be saved over it.
		elements.bioInput.disabled = false;
		elements.saveBioBtn.disabled = false;
		updateBioCount();
	} catch (error) {
		setStatus(elements.bioStatus, `Could not load the About Me text: ${error.message}`, 'error');
	}
}

elements.bioInput.addEventListener('input', () => {
	markInvalid(elements.bioInput, false);
	updateBioCount();
});

elements.bioForm.addEventListener('submit', async event => {
	event.preventDefault();
	const bio = elements.bioInput.value;
	if (charCount(bio.trim()) > maxBioChars) {
		markInvalid(elements.bioInput, true);
		setStatus(elements.bioStatus, `The About Me text can be at most ${maxBioChars} characters.`, 'error');
		elements.bioInput.focus();
		return;
	}

	elements.saveBioBtn.disabled = true;
	setStatus(elements.bioStatus, 'Saving...');
	try {
		const config = await requestJson('/v1/root/about_me/config', { bio });
		elements.bioInput.value = config.bio;
		updateBioCount();
		setStatus(
			elements.bioStatus,
			config.bio === '' ? 'About Me section cleared. It is now hidden on your profile.' : 'About Me section saved.',
			'success',
		);
	} catch (error) {
		setStatus(elements.bioStatus, error.message, 'error');
	} finally {
		elements.saveBioBtn.disabled = false;
	}
});

// --- Page ---

window.addEventListener('scroll', () => {
	elements.header.classList.toggle('scrolled', window.scrollY > 40);
});

loadCalendar();
loadBio();
