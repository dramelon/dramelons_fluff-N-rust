/**
 * Modal testing page controller (root site /modaltesting).
 * Opens every kind of CustomModal dialog and toast, mounts the standalone
 * dropdown, password input, and switches, and calls the server test API, logging each
 * returned value. Ported from the old dashboard's
 * controllers/temp/modaltesting.js; sections 5-8 are new.
 *
 * CustomModal `message` strings are HTML, so server data is never put in a
 * message: it goes in a <pre> element passed as `html`, as text.
 */

(function () {
	'use strict';

	const RESPOND_URL = '/v1/root/modaltesting/respond';

	function logResult(type, payload) {
		const display = document.getElementById('modalResultDisplay');
		if (!display) return;
		const timestamp = new Date().toLocaleTimeString();
		const formatted = typeof payload === 'object' ? JSON.stringify(payload, null, 2) : String(payload);
		display.textContent = `[${timestamp}] [${type}] Returned Value:\n${formatted}\n\n` + (display.textContent.startsWith('//') ? '' : display.textContent);
	}

	function on(id, handler) {
		const el = document.getElementById(id);
		if (el) el.addEventListener('click', handler);
	}

	/**
	 * Sends a test request. Resolves to { status, ok, body, json } for any
	 * HTTP answer (body is the parsed JSON, or the raw text if it isn't JSON),
	 * or { status: 0, ok: false, error } when the request never got an answer.
	 */
	async function sendToServer(payload, rawBody) {
		try {
			const res = await fetch(RESPOND_URL, {
				method: 'POST',
				headers: { 'Content-Type': 'application/json' },
				body: rawBody !== undefined ? rawBody : JSON.stringify(payload)
			});
			const text = await res.text();
			let body = text;
			let json = false;
			try {
				body = JSON.parse(text);
				json = true;
			} catch (e) {
				// Not JSON: keep the text.
			}
			return { status: res.status, ok: res.ok, body, json };
		} catch (err) {
			return { status: 0, ok: false, error: String(err) };
		}
	}

	/**
	 * A status pill and the response body as text, for a modal's `html`.
	 */
	function responseElement(result) {
		const wrapper = document.createElement('div');
		wrapper.className = 'server-response';

		const pill = document.createElement('span');
		pill.className = `server-response-status ${result.ok ? 'ok' : 'failed'}`;
		pill.textContent = result.status ? `HTTP ${result.status}` : 'No response';
		wrapper.appendChild(pill);

		const pre = document.createElement('pre');
		const shown = result.status ? result.body : result.error;
		pre.textContent = typeof shown === 'string' ? shown : JSON.stringify(shown, null, 2);
		wrapper.appendChild(pre);
		return wrapper;
	}

	/**
	 * Shows a server result: a success toast and alert for 2xx, an error alert
	 * with the server's own message otherwise.
	 */
	async function showServerResult(label, result) {
		logResult(`${label} -> HTTP ${result.status || 'none'}`, result.status ? result.body : result.error);
		if (result.ok) {
			CustomModal.toast(`Server answered ${result.status}.`, { type: 'success' });
			return CustomModal.alert('The server accepted the request and answered:', {
				title: 'Server Response',
				type: 'success',
				html: responseElement(result)
			});
		}
		const serverMessage = result.json && result.body && typeof result.body.error === 'string'
			? result.body.error
			: null;
		CustomModal.toast(serverMessage || 'The request failed.', { type: 'error' });
		return CustomModal.alert(
			result.status ? 'The server refused the request. Its message is below.' : 'The request did not reach the server.',
			{
				title: result.status ? `Server Error ${result.status}` : 'Network Error',
				type: result.status >= 500 || !result.status ? 'error' : 'warning',
				html: responseElement(result)
			}
		);
	}

	function init() {
		// Clear console logs button
		on('btnClearLogs', () => {
			const display = document.getElementById('modalResultDisplay');
			if (display) display.textContent = '// Console output cleared.';
		});

		// 1. Alert Triggers
		const btnAlertInfo = document.getElementById('btnAlertInfo');
		if (btnAlertInfo) {
			btnAlertInfo.addEventListener('click', async () => {
				const res = await CustomModal.alert('This is a clean informational alert dialog informing the user about general system updates.', {
					title: 'System Information',
					type: 'info'
				});
				logResult('CustomModal.alert(info)', res);
			});
		}

		const btnAlertSuccess = document.getElementById('btnAlertSuccess');
		if (btnAlertSuccess) {
			btnAlertSuccess.addEventListener('click', async () => {
				const res = await CustomModal.alert('Configuration changes have been saved and applied to the bot cluster.', {
					title: 'Operation Succeeded',
					type: 'success',
					buttonText: 'Awesome!'
				});
				logResult('CustomModal.alert(success)', res);
			});
		}

		const btnAlertWarning = document.getElementById('btnAlertWarning');
		if (btnAlertWarning) {
			btnAlertWarning.addEventListener('click', async () => {
				const res = await CustomModal.alert('API rate limit reached for secondary endpoint. Some requests might be throttled.', {
					title: 'Rate Limit Warning',
					type: 'warning',
					buttonText: 'Understood'
				});
				logResult('CustomModal.alert(warning)', res);
			});
		}

		const btnAlertError = document.getElementById('btnAlertError');
		if (btnAlertError) {
			btnAlertError.addEventListener('click', async () => {
				const res = await CustomModal.alert('Failed to connect to backend Discord Gateway shard #3. Please check firewall rules.', {
					title: 'Connection Error',
					type: 'error',
					buttonText: 'Dismiss'
				});
				logResult('CustomModal.alert(error)', res);
			});
		}

		// 2. Confirmation Dialogs
		const btnConfirmStandard = document.getElementById('btnConfirmStandard');
		if (btnConfirmStandard) {
			btnConfirmStandard.addEventListener('click', async () => {
				const confirmed = await CustomModal.confirm('Would you like to sync the server permissions with the discord bot cache now?', {
					title: 'Synchronize Cache?',
					confirmText: 'Yes, Sync Now',
					cancelText: 'Not Now'
				});
				logResult('CustomModal.confirm', confirmed);
			});
		}

		const btnConfirmDanger = document.getElementById('btnConfirmDanger');
		if (btnConfirmDanger) {
			btnConfirmDanger.addEventListener('click', async () => {
				const confirmed = await CustomModal.confirm('Are you sure you want to purge all active session tokens? All logged-in users will need to reconnect.', {
					title: 'Purge Active Sessions?',
					danger: true,
					confirmText: 'Purge Everything',
					cancelText: 'Cancel'
				});
				logResult('CustomModal.confirm(danger)', confirmed);
			});
		}

		const btnConfirmMultiChoice = document.getElementById('btnConfirmMultiChoice');
		if (btnConfirmMultiChoice) {
			btnConfirmMultiChoice.addEventListener('click', async () => {
				const action = await CustomModal.show({
					title: 'Choose Deployment Target',
					message: 'Select the environment where you would like to deploy the latest bot configuration build.',
					type: 'info',
					buttons: [
						{ text: 'Cancel', value: 'cancel', type: 'secondary' },
						{ text: 'Deploy to Staging', value: 'staging', type: 'warning' },
						{ text: 'Deploy to Production', value: 'production', type: 'primary' }
					]
				});
				logResult('CustomModal.show(Multi-buttons)', action);
			});
		}

		// 3. Text & Number Prompts
		const btnPromptText = document.getElementById('btnPromptText');
		if (btnPromptText) {
			btnPromptText.addEventListener('click', async () => {
				const val = await CustomModal.prompt('Please enter the custom bot activity status message:', {
					title: 'Update Bot Activity',
					placeholder: 'e.g. Playing with Dragons',
					defaultValue: 'Fluffingiously Dragooon v2.0',
					validate: (text) => {
						if (!text || text.trim().length < 3) {
							return 'Activity text must be at least 3 characters long.';
						}
						return true;
					}
				});
				logResult('CustomModal.prompt(text)', val);
			});
		}

		const btnPromptNumber = document.getElementById('btnPromptNumber');
		if (btnPromptNumber) {
			btnPromptNumber.addEventListener('click', async () => {
				const num = await CustomModal.prompt('Set the maximum concurrent audio stream buffer limit (1 - 100):', {
					title: 'Audio Buffer Configuration',
					inputType: 'number',
					defaultValue: 25,
					min: 1,
					max: 100,
					step: 1,
					validate: (val) => {
						if (val === null || isNaN(val)) return 'Please enter a valid number.';
						if (val < 1 || val > 100) return 'Number must be between 1 and 100.';
						return true;
					}
				});
				logResult('CustomModal.prompt(number)', num);
			});
		}

		const btnPromptTextarea = document.getElementById('btnPromptTextarea');
		if (btnPromptTextarea) {
			btnPromptTextarea.addEventListener('click', async () => {
				const note = await CustomModal.prompt('Enter notes or markdown announcement to dispatch to server logs:', {
					title: 'Guild Announcement Note',
					inputType: 'textarea',
					placeholder: 'Enter detailed announcement notes here...',
					confirmText: 'Post Note'
				});
				logResult('CustomModal.prompt(textarea)', note);
			});
		}

		// 4. Dynamic Password & Dropdowns
		const btnPromptPassword = document.getElementById('btnPromptPassword');
		if (btnPromptPassword) {
			btnPromptPassword.addEventListener('click', async () => {
				const secretKey = await CustomModal.prompt('Please enter the administrative master token to authorize this operation.<br>(Notice: Characters are temporarily visible as you type before converting to dots)', {
					title: 'Admin Master Key Authorization',
					inputType: 'password',
					icon: 'lock',
					placeholder: 'Enter master secret...',
					validate: (pw) => {
						if (!pw || pw.length < 6) return 'Master key must be at least 6 characters.';
						return true;
					}
				});
				logResult('CustomModal.prompt(password)', secretKey);
			});
		}

		const btnPromptSingleSelect = document.getElementById('btnPromptSingleSelect');
		if (btnPromptSingleSelect) {
			btnPromptSingleSelect.addEventListener('click', async () => {
				const choice = await CustomModal.prompt('Select the primary server log level severity to filter:', {
					title: 'Filter Log Level',
					inputType: 'dropdown',
					placeholder: 'Choose severity level...',
					options: [
						{ label: 'DEBUG - Verbose diagnostic information', value: 'debug' },
						{ label: 'INFO - Standard operational events', value: 'info' },
						{ label: 'WARN - Potential warning issues', value: 'warn' },
						{ label: 'ERROR - Unhandled exceptions & errors', value: 'error' },
						{ label: 'CRITICAL - System crash / critical failures', value: 'critical' }
					],
					defaultValue: 'info'
				});
				logResult('CustomModal.prompt(single-dropdown)', choice);
			});
		}

		const btnPromptMultiSelect = document.getElementById('btnPromptMultiSelect');
		if (btnPromptMultiSelect) {
			btnPromptMultiSelect.addEventListener('click', async () => {
				const selectedFeatures = await CustomModal.prompt('Select all bot feature modules you wish to enable for this guild:', {
					title: 'Feature Modules Selector',
					inputType: 'dropdown',
					isMulti: true,
					placeholder: 'Select one or more modules...',
					options: [
						{ label: '🐉 Dragon AI Assistant', value: 'dragon_ai' },
						{ label: '🛡️ Auto-Moderation & Anti-Spam', value: 'auto_mod' },
						{ label: '🎵 Hi-Fi Voice Stream Engine', value: 'voice_engine' },
						{ label: '📊 Guild Telemetry & Analytics', value: 'analytics' },
						{ label: '🎮 Fun & Minigames System', value: 'minigames' },
						{ label: '🎫 Custom Ticket Support System', value: 'tickets' },
						{ label: '📜 Audit Log Streaming', value: 'audit_logs' }
					],
					defaultValue: ['dragon_ai', 'voice_engine'],
					validate: (items) => {
						if (!items || items.length === 0) return 'Please select at least 1 feature module.';
						return true;
					}
				});
				logResult('CustomModal.prompt(multi-dropdown-chips)', selectedFeatures);
			});
		}

		// 5. Toasts
		const toasts = {
			btnToastInfo: ['Background sync started for 3 guilds.', 'info'],
			btnToastSuccess: ['Settings saved.', 'success'],
			btnToastWarning: ['Session expires in 5 minutes.', 'warning'],
			btnToastError: ['Could not reach the Discord gateway.', 'error']
		};
		Object.entries(toasts).forEach(([id, [message, type]]) => {
			on(id, () => {
				CustomModal.toast(message, { type });
				logResult(`CustomModal.toast(${type})`, message);
			});
		});
		on('btnToastStack', () => {
			['info', 'success', 'warning'].forEach((type, index) => {
				setTimeout(() => CustomModal.toast(`Stacked toast ${index + 1} of 3 (${type})`, { type, duration: 4000 }), index * 250);
			});
			logResult('CustomModal.toast(stack)', 3);
		});

		// 6. Standalone dropdown and password input
		const regionDropdown = CustomModal.createDropdown('#standaloneDropdown', {
			options: [
				{ label: 'Asia (Bangkok)', value: 'asia-bkk' },
				{ label: 'Europe (Frankfurt)', value: 'eu-fra' },
				{ label: 'North America (Virginia)', value: 'na-iad' },
				{ label: 'South America (Sao Paulo)', value: 'sa-gru' },
				{ label: 'Oceania (Sydney)', value: 'oc-syd' }
			],
			defaultValue: 'asia-bkk',
			placeholder: 'Choose a region...',
			onChange: (value) => logResult('createDropdown onChange', value)
		});
		const apiKeyInput = CustomModal.createPasswordInput('#standalonePassword', {
			placeholder: 'Type a pretend API key...'
		});
		on('btnReadStandalone', () => {
			const values = {
				region: regionDropdown ? regionDropdown.getValue() : null,
				apiKeyLength: apiKeyInput && typeof apiKeyInput.getValue === 'function' ? apiKeyInput.getValue().length : null
			};
			logResult('Standalone values', values);
			CustomModal.toast(`Region: ${values.region || 'none'}, key length: ${values.apiKeyLength ?? 0}`, { type: 'info' });
		});

		// 7. Custom switch
		const onOff = CustomModal.createSwitch('#switchOnOff', {
			defaultValue: true,
			labelledBy: 'switchOnOffLabel',
			onChange: (value) => logResult('createSwitch (On/Off) onChange', value)
		});
		const three = CustomModal.createSwitch('#switchThree', {
			options: [
				{ label: 'Light', value: 'light' },
				{ label: 'Dark', value: 'dark' },
				{ label: 'Auto', value: 'auto' }
			],
			defaultValue: 'auto',
			labelledBy: 'switchThreeLabel',
			onChange: (value) => logResult('createSwitch (3 options) onChange', value)
		});
		const locked = CustomModal.createSwitch('#switchDisabled', {
			options: ['Allow', 'Ask', 'Block'],
			defaultValue: 'Ask',
			disabled: true,
			labelledBy: 'switchDisabledLabel',
			onChange: (value) => logResult('createSwitch (lockable) onChange', value)
		});
		let lockedOn = true;
		const wideMode = document.getElementById('switchWideMode');
		const wide = CustomModal.createSwitch('#switchWide', {
			options: [
				{ label: 'Today only', value: 'day' },
				{ label: 'This week', value: 'week' },
				{ label: 'This month', value: 'month' },
				{ label: 'This quarter', value: 'quarter' },
				{ label: 'Since the beginning', value: 'all' }
			],
			defaultValue: 'week',
			labelledBy: 'switchWideLabel',
			onChange: (value) => logResult('createSwitch (wide) onChange', value)
		});
		const widthRange = document.getElementById('switchWidthRange');
		const widthValue = document.getElementById('switchWidthValue');
		const wideBox = document.getElementById('switchWideBox');
		function showWidth() {
			if (!widthRange || !wideBox) return;
			wideBox.style.width = `${widthRange.value}px`;
			if (widthValue) widthValue.textContent = `${widthRange.value}px`;
		}
		if (widthRange) widthRange.addEventListener('input', showWidth);
		showWidth();
		// The swap happens in a ResizeObserver callback; show the result after it.
		if (wideBox && wide && typeof ResizeObserver === 'function') {
			new ResizeObserver(() => requestAnimationFrame(() => {
				if (wideMode) wideMode.textContent = wide.mode;
			})).observe(wideBox);
		}
		on('btnToggleLocked', () => {
			lockedOn = !lockedOn;
			if (locked) locked.setDisabled(lockedOn);
			logResult('createSwitch setDisabled', lockedOn);
		});
		on('btnReadSwitches', () => {
			const values = {
				notifications: onOff ? onOff.getValue() : null,
				theme: three ? three.getValue() : null,
				locked: locked ? locked.getValue() : null,
				period: wide ? wide.getValue() : null,
				periodShownAs: wide ? wide.mode : null
			};
			logResult('Switch values', values);
		});

		// 8. Server responses
		on('btnServerEcho', async () => {
			const text = await CustomModal.prompt('Type anything. The server sends it back with its type and the server time.', {
				title: 'Echo Through the Server',
				placeholder: 'e.g. Hello, dragon!',
				defaultValue: 'Hello from the modal lab',
				confirmText: 'Send'
			});
			logResult('CustomModal.prompt(echo)', text);
			if (text === null || text === undefined) return;
			const result = await sendToServer({ status: 200, value: text });
			await showServerResult('POST respond (echo)', result);
		});

		on('btnServerStatus', async () => {
			const status = await CustomModal.prompt('Pick the HTTP status code the server should answer with:', {
				title: 'Server Status Code',
				inputType: 'dropdown',
				placeholder: 'Choose a status...',
				options: [
					{ label: '200 OK', value: '200' },
					{ label: '201 Created', value: '201' },
					{ label: '400 Bad Request', value: '400' },
					{ label: '403 Forbidden', value: '403' },
					{ label: '404 Not Found', value: '404' },
					{ label: '429 Too Many Requests', value: '429' },
					{ label: '500 Internal Server Error', value: '500' },
					{ label: '503 Service Unavailable', value: '503' }
				],
				defaultValue: '404',
				confirmText: 'Send'
			});
			logResult('CustomModal.prompt(status)', status);
			if (!status) return;
			const result = await sendToServer({ status: Number(status), value: { picked: Number(status) } });
			await showServerResult(`POST respond (${status})`, result);
		});

		on('btnServerSlow', async () => {
			const go = await CustomModal.confirm('The server will wait 2 seconds before answering. A toast shows while you wait.', {
				title: 'Slow Server Response',
				confirmText: 'Start',
				cancelText: 'Cancel'
			});
			logResult('CustomModal.confirm(slow)', go);
			if (!go) return;
			CustomModal.toast('Waiting for the server...', { type: 'info', duration: 2000 });
			const started = performance.now();
			const result = await sendToServer({ status: 200, delay_ms: 2000, value: 'slow' });
			logResult('Round trip (ms)', Math.round(performance.now() - started));
			await showServerResult('POST respond (slow)', result);
		});

		on('btnServerInvalid', async () => {
			const kind = await CustomModal.show({
				title: 'Send an Invalid Request',
				message: 'Which mistake should the request make? The server checks it and answers 400 with a reason.',
				type: 'warning',
				buttons: [
					{ text: 'Cancel', value: null, type: 'secondary' },
					{ text: 'Status 302', value: 'status', type: 'warning' },
					{ text: 'Delay 9s', value: 'delay', type: 'warning' },
					{ text: 'Broken JSON', value: 'json', type: 'danger' }
				]
			});
			logResult('CustomModal.show(invalid kind)', kind);
			if (!kind) return;
			let result;
			if (kind === 'status') result = await sendToServer({ status: 302 });
			else if (kind === 'delay') result = await sendToServer({ delay_ms: 9000 });
			else result = await sendToServer(null, '{ "status": 200, ');
			await showServerResult(`POST respond (invalid: ${kind})`, result);
		});
	}

	if (document.readyState === 'loading') {
		document.addEventListener('DOMContentLoaded', init);
	} else {
		init();
	}
})();
