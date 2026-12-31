<script>
	import Question from "phosphor-svelte/lib/Question";

	let show = false;
</script>

<!-- svelte-ignore a11y-no-static-element-interactions -->
<div class="inline-block align-middle leading-none cursor-help" on:mouseenter={() => (show = true)} on:mouseleave={() => (show = false)}>
	<Question size="17" class="text-neutral-500 hover:text-neutral-300 transition-colors" />
	{#if show}
		<div class="sd-glass sd-pop absolute mt-2 p-3 w-96 text-xs leading-relaxed text-neutral-300 rounded-xl z-40">
			<slot />
		</div>
	{/if}
</div>
