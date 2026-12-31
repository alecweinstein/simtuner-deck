<script lang="ts">
	export let icon: string;
	export let name: string;
	export let subtitle: string;
	export let hidden: boolean = false;
	export let disconnected: boolean = false;
	export let action: () => void;
	export let actionLabel: string = "";
	export let secondaryAction: (() => void) | undefined = undefined;
	export let secondaryActionLabel: string = "";
</script>

<div class="sd-plugin-card group flex flex-row items-center m-2 p-3 rounded-2xl" class:hidden>
	<img
		src={icon}
		class="sd-plugin-icon w-16 h-16 shrink-0 rounded-[14px]"
		class:opacity-60={disconnected}
		class:grayscale={disconnected}
		alt={name}
		loading="lazy"
	/>
	<div class="ml-3.5 mr-2 min-w-0 text-[12.5px] text-neutral-500 wrap-anywhere tabular-nums" class:opacity-75={disconnected}>
		<p class="mb-0.5 text-[13.5px] font-semibold text-neutral-100">{name}</p>
		<slot name="subtitle">{subtitle}</slot>
	</div>

	<div
		class="flex flex-col items-center gap-1 ml-auto mr-1 text-neutral-500 [&>button]:grid [&>button]:place-items-center [&>button]:w-8 [&>button]:h-8 [&>button]:rounded-lg [&>button:hover]:bg-white/[0.07] [&_svg]:size-[19px]! [&_svg]:mt-0!"
	>
		{#if secondaryAction}
			<button on:click={secondaryAction} aria-label={secondaryActionLabel}>
				<slot name="secondary" />
			</button>
		{/if}
		<button on:click={action} aria-label={actionLabel}>
			<slot />
		</button>
	</div>
</div>

<style>
	.sd-plugin-card {
		background: linear-gradient(180deg, rgb(255 255 255 / 0.04), rgb(255 255 255 / 0.015));
		border: 1px solid var(--sd-hairline);
		box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.04);
		transition:
			border-color 160ms var(--sd-ease),
			background-color 160ms var(--sd-ease),
			transform 160ms var(--sd-ease);
	}
	.sd-plugin-card:hover {
		border-color: rgb(34 226 126 / 0.28);
		background-color: rgb(255 255 255 / 0.02);
	}
	.sd-plugin-icon {
		background: #000;
		box-shadow:
			0 0 0 1px rgb(255 255 255 / 0.08),
			0 6px 14px -4px rgb(0 0 0 / 0.7);
		object-fit: cover;
	}
</style>
