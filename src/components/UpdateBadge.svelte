<script lang="ts">
	import { t } from "$lib/i18n";
	import { settingsOpenRequest, showUpdateBadge, startUpdateChecks, updateState } from "$lib/updates";

	startUpdateChecks();
</script>

{#if $showUpdateBadge && $updateState.latest}
	<button
		class="sd-update-badge"
		on:click={() => settingsOpenRequest.set(true)}
		title={$t("updates.badge.tooltip", { version: $updateState.latest })}
		aria-label={$t("updates.badge.tooltip", { version: $updateState.latest })}
	>
		<svg width="13" height="13" viewBox="0 0 16 16" fill="none" aria-hidden="true"
			><path d="M8 2.5v8M4.5 7.5 8 11l3.5-3.5M3 13.5h10" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" /></svg
		>
		<span>{$t("updates.badge", { version: $updateState.latest })}</span>
	</button>
{/if}

<style>
	.sd-update-badge {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		height: 28px;
		padding: 0 10px;
		margin-right: 6px;
		border-radius: 999px;
		font-size: 12px;
		font-weight: 600;
		color: #d7ffe9;
		background: linear-gradient(180deg, rgb(34 226 126 / 0.22), rgb(34 226 126 / 0.12));
		border: 1px solid rgb(34 226 126 / 0.5);
		box-shadow: 0 0 12px rgb(34 226 126 / 0.18);
		white-space: nowrap;
	}
	.sd-update-badge:hover {
		color: #fff;
		border-color: rgb(34 226 126 / 0.8);
	}
</style>
