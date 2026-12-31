<script lang="ts">
	import { t } from "$lib/i18n";
	import { PRODUCT_NAME } from "$lib/singletons";

	import { invoke } from "@tauri-apps/api/core";

	let buildInfo: string;
	(async () => (buildInfo = await invoke("get_build_info")))();
</script>

<div class="flex flex-col justify-center items-center w-full h-full text-center text-neutral-300">
	<div class="w-96 text-[13px] leading-relaxed text-neutral-400">
		<div class="relative mx-auto mb-6 w-max">
			<svg width="168" height="96" viewBox="0 0 168 96" fill="none" aria-hidden="true">
				<defs>
					<linearGradient id="sd-nd-body" x1="0" y1="0" x2="0" y2="96" gradientUnits="userSpaceOnUse">
						<stop offset="0" stop-color="#1c1f23" />
						<stop offset="1" stop-color="#0e1012" />
					</linearGradient>
				</defs>
				<rect x="4" y="6" width="160" height="84" rx="18" fill="url(#sd-nd-body)" stroke="rgb(255 255 255 / 0.1)" />
				{#each [0, 1, 2, 3, 4] as c}
					{#each [0, 1, 2] as r}
						<rect x={16 + c * 23} y={16 + r * 23} width="18" height="18" rx="5" fill="#0a0b0d" stroke="rgb(255 255 255 / 0.06)" />
					{/each}
				{/each}
				<line x1="133.5" y1="18" x2="133.5" y2="78" stroke="rgb(255 255 255 / 0.07)" stroke-width="1.5" />
				{#each [0, 1, 2] as r}
					<rect x="139" y={16 + r * 23} width="15" height="18" rx="5" fill="#0a0b0d" stroke="rgb(255 255 255 / 0.06)" />
				{/each}
			</svg>
			<span class="absolute -right-1 -bottom-1 grid place-items-center w-7 h-7 rounded-full bg-[#121417] border border-white/10">
				<span class="w-2 h-2 rounded-full bg-amber-400 shadow-[0_0_8px_rgb(251_191_36/0.6)]"></span>
			</span>
		</div>
		<h2 class="mb-2 text-[17px] font-semibold tracking-[-0.01em] text-neutral-50">{$t("no_devices_detected.title")}</h2>
		<p class="mb-2">{$t("no_devices_detected.check_connection")}</p>
		{#if buildInfo?.split("</summary>")[0]?.includes("linux")}
			<p class="mb-2">{$t("no_devices_detected.check_udev")}</p>
		{/if}
		<p class="mb-5">{$t("no_devices_detected.install_plugin")}</p>
		<button class="sd-btn" on:click={() => invoke("restart")}>
			{$t("no_devices_detected.restart", { PRODUCT_NAME })}
		</button>
	</div>
</div>
