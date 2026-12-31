<script lang="ts">
	// Sim Deck 2.16.0: short messages from the backend ("simdeck_toast"), e.g. "Linked GSPro to GSPro.exe".
	import { listen } from "@tauri-apps/api/event";
	import { onDestroy } from "svelte";

	type Toast = { id: number; kind: "ok" | "warn"; message: string };
	let toasts: Toast[] = [];
	let next = 1;
	const unlisten = listen<{ kind: "ok" | "warn"; message: string }>("simdeck_toast", ({ payload }) => {
		const id = next++;
		toasts = [...toasts, { id, kind: payload.kind, message: payload.message }].slice(-3);
		setTimeout(() => (toasts = toasts.filter((t) => t.id !== id)), 7000);
	});
	onDestroy(() => unlisten.then((f) => f()));
</script>

<div class="fixed bottom-4 left-1/2 -translate-x-1/2 z-40 flex flex-col gap-2 items-center pointer-events-none" aria-live="polite">
	{#each toasts as toast (toast.id)}
		<div class="sd-toast pointer-events-auto max-w-xl px-4 py-2.5 rounded-xl text-[12.5px]" class:sd-toast-warn={toast.kind === "warn"}>{toast.message}</div>
	{/each}
</div>

<style>
	.sd-toast {
		color: #e9fff3;
		background: rgb(16 30 22 / 0.95);
		border: 1px solid rgb(34 226 126 / 0.45);
		box-shadow: 0 10px 30px -10px rgb(0 0 0 / 0.8);
	}
	.sd-toast-warn {
		color: #fff3d6;
		background: rgb(34 26 12 / 0.95);
		border-color: rgb(245 180 60 / 0.55);
	}
</style>
