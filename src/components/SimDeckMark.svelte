<script lang="ts" context="module">
	let counter = 0;
</script>

<script lang="ts">
	// Vector Sim Deck mark: the green bolt tile with the 3×2 keypad badge, drawn as SVG so it stays razor sharp at any DPI.
	export let size: number = 28;
	export let glow: boolean = true;
	const uid = `sdm${++counter}`;
</script>

<svg width={size} height={size} viewBox="0 0 64 64" fill="none" xmlns="http://www.w3.org/2000/svg" aria-hidden="true" class="shrink-0">
	<defs>
		<linearGradient id="{uid}-tile" x1="0" y1="0" x2="0" y2="64" gradientUnits="userSpaceOnUse">
			<stop offset="0" stop-color="#121416" />
			<stop offset="1" stop-color="#050607" />
		</linearGradient>
		<linearGradient id="{uid}-rim" x1="6" y1="4" x2="58" y2="60" gradientUnits="userSpaceOnUse">
			<stop offset="0" stop-color="#8dffa0" />
			<stop offset="0.55" stop-color="#2be37f" />
			<stop offset="1" stop-color="#00b04a" />
		</linearGradient>
		<linearGradient id="{uid}-bolt" x1="32" y1="11" x2="32" y2="53" gradientUnits="userSpaceOnUse">
			<stop offset="0" stop-color="#b6ffc4" />
			<stop offset="0.5" stop-color="#4dfa8a" />
			<stop offset="1" stop-color="#12cf62" />
		</linearGradient>
		{#if glow}
			<filter id="{uid}-glow" x="-40%" y="-40%" width="180%" height="180%">
				<feGaussianBlur stdDeviation="2.2" result="b" />
				<feMerge>
					<feMergeNode in="b" />
					<feMergeNode in="SourceGraphic" />
				</feMerge>
			</filter>
		{/if}
	</defs>
	<rect x="2.5" y="2.5" width="59" height="59" rx="15" fill="url(#{uid}-tile)" />
	<rect x="2.5" y="2.5" width="59" height="59" rx="15" stroke="url(#{uid}-rim)" stroke-width="2.6" />
	<rect x="5" y="5" width="54" height="54" rx="12.5" stroke="white" stroke-opacity="0.06" stroke-width="1" />
	<g filter={glow ? `url(#${uid}-glow)` : undefined}>
		<path d="M25 17.5H17.5V46.5H22" stroke="#2be37f" stroke-width="3.2" stroke-linejoin="round" stroke-linecap="round" opacity="0.92" />
		<path d="M39 46.5H46.5V17.5H42" stroke="#2be37f" stroke-width="3.2" stroke-linejoin="round" stroke-linecap="round" opacity="0.92" />
		<path
			d="M36.6 11.5 22.4 34.6H31.2L27.4 52.5 42.6 28.4H33.6L37.8 11.5Z"
			fill="url(#{uid}-bolt)"
			stroke="#0b2a17"
			stroke-width="0.8"
			stroke-linejoin="round"
		/>
	</g>
	<rect x="38.5" y="41.5" width="21" height="15" rx="3.6" fill="#08130c" stroke="#6eff78" stroke-width="1.6" />
	{#each [0, 1, 2] as c}
		{#each [0, 1] as r}
			<rect x={41.2 + c * 5.6} y={44.1 + r * 5.4} width="4.4" height="4.2" rx="1.1" fill="#6eff78" />
		{/each}
	{/each}
</svg>
