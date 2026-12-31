<script>
	import "../app.css";
	import { invoke } from "@tauri-apps/api/core";

	// Using the Sim Deck window counts as activity: idle decks wake and their idle timer restarts.
	let lastActivity = 0;
	function windowActivity() {
		const now = Date.now();
		if (now - lastActivity < 5000) return;
		lastActivity = now;
		invoke("note_window_activity").catch(() => {});
	}
</script>

<svelte:window on:pointerdown={windowActivity} on:keydown={windowActivity} on:wheel|passive={windowActivity} />

<slot />
