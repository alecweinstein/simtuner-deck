<script lang="ts">
	import { onDestroy, tick } from "svelte";

	export let show = false;
	export let label = "";

	let popupEl: HTMLDivElement;
	let previousFocus: HTMLElement | null = null;

	$: if (show) {
		previousFocus = document.activeElement as HTMLElement | null;
		tick().then(() => popupEl?.focus());
	} else if (previousFocus) {
		previousFocus.focus();
		previousFocus = null;
	}

	onDestroy(() => previousFocus?.focus());
</script>

{#if show}
	<div class="sd-scrim fixed inset-0 z-30" aria-hidden="true"></div>
	<div
		bind:this={popupEl}
		class="sd-dialog sd-pop fixed top-0 left-0 m-3 p-5 w-[calc(100%-1.5rem)] h-[calc(100%-1.5rem)] rounded-2xl z-30"
		class:flex={$$slots.header || $$slots.footer}
		class:flex-col={$$slots.header || $$slots.footer}
		class:overflow-auto={!$$slots.header && !$$slots.footer}
		role="dialog"
		tabindex="-1"
		aria-label={label}
	>
		{#if $$slots.header}
			<div class="shrink-0">
				<slot name="header" />
			</div>
		{/if}
		<div class="flex-1" class:overflow-auto={$$slots.header || $$slots.footer}>
			<slot />
		</div>
		{#if $$slots.footer}
			<div class="shrink-0">
				<slot name="footer" />
			</div>
		{/if}
	</div>
{/if}

<style>
	.sd-scrim {
		background: rgb(4 5 6 / 0.55);
		-webkit-backdrop-filter: blur(6px);
		backdrop-filter: blur(6px);
	}
	.sd-dialog:focus {
		outline: none;
	}
	.sd-dialog {
		background:
			radial-gradient(900px 300px at 50% -80px, rgb(34 226 126 / 0.05), transparent 70%), linear-gradient(180deg, rgb(22 24 28 / 0.96), rgb(15 17 19 / 0.97));
		-webkit-backdrop-filter: blur(24px) saturate(140%);
		backdrop-filter: blur(24px) saturate(140%);
		border: 1px solid var(--sd-hairline-strong);
		box-shadow:
			0 30px 80px -20px rgb(0 0 0 / 0.85),
			0 0 0 1px rgb(0 0 0 / 0.6),
			inset 0 1px 0 rgb(255 255 255 / 0.06);
	}
</style>
