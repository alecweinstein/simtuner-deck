/// <reference lib="deno.ns" />
function assertEquals(actual: unknown, expected: unknown) {
	if (JSON.stringify(actual) !== JSON.stringify(expected)) throw new Error(`expected ${JSON.stringify(expected)}, got ${JSON.stringify(actual)}`);
}
import {
	ALL_POSITIONS,
	GOLF_HOME,
	MAIN_POSITIONS,
	NO_SIM_CHECKS,
	keyLabel,
	keyNumber,
	overall,
	simAutoChecksPassed,
	simFailures,
	simPassed,
	stripNumber,
	updateSimChecks,
	type SimStatus,
} from "../src/lib/deviceTest.ts";

const base: SimStatus = {
	device_registered: true,
	device_plugin_connected: true,
	strip_plugin_connected: true,
	selected_profile: GOLF_HOME,
	golf_home_exists: true,
	golf_home_keys: 18,
	strip_keys: 8,
	strip_images: 0,
	strip_tiles: 0,
	press_position: 3,
	press_label: "Sim Tuner",
	presses: [],
	switched_to: null,
	sim_tuner_reachable: false,
};

Deno.test("15 main keys numbered in reading order, 3 strip tiles on the right", () => {
	assertEquals(ALL_POSITIONS.length, 18);
	assertEquals(MAIN_POSITIONS.length, 15);
	assertEquals(
		MAIN_POSITIONS.map(keyNumber),
		Array.from({ length: 15 }, (_, i) => i + 1),
	);
	assertEquals([5, 11, 17].map(stripNumber), [1, 2, 3]);
	assertEquals(keyNumber(5), 0);
	assertEquals(keyNumber(6), 6);
	assertEquals(keyLabel(17), "strip tile 3");
});

Deno.test("overall passes only when every check passes", () => {
	assertEquals(overall(["PASS", "PASS", "PASS", "PASS"]), "PASS");
	assertEquals(overall(["PASS", "PASS", "PASS", "FAIL"]), "FAIL");
	assertEquals(overall(["PASS", "NOT RUN", "PASS", "PASS"]), "FAIL");
});

Deno.test("Runs Sim Deck needs live tiles before the key press counts", () => {
	let c = updateSimChecks(NO_SIM_CHECKS, base);
	assertEquals(simAutoChecksPassed(c), false);
	// a press before the tiles are live does not count yet
	c = updateSimChecks(c, { ...base, presses: [3], switched_to: "Sim Tuner" });
	assertEquals(c.keyPressed, false);
	c = updateSimChecks(c, { ...base, strip_images: 4, strip_tiles: 3, presses: [3] });
	assertEquals(simAutoChecksPassed(c), true);
	assertEquals(c.keyPressed, true);
	assertEquals(simPassed(c), false);
	// page changed, then the test sends it back
	c = updateSimChecks(c, { ...base, selected_profile: "Sim Tuner", strip_images: 9, strip_tiles: 5, presses: [3], switched_to: "Sim Tuner" });
	assertEquals(c.pageSwitched, true);
	assertEquals(c.backOnHome, false);
	c = updateSimChecks(c, { ...base, strip_images: 12, strip_tiles: 5, presses: [3], switched_to: GOLF_HOME });
	assertEquals(simPassed(c), true);
	assertEquals(simFailures(c), []);
});

Deno.test("failures name what is missing", () => {
	const c = updateSimChecks(NO_SIM_CHECKS, { ...base, strip_plugin_connected: false, golf_home_exists: false, golf_home_keys: 0 });
	assertEquals(simFailures(c).includes("strip plugin not connected"), true);
	assertEquals(simFailures(c).includes("Golf Home page missing or empty"), true);
	assertEquals(simPassed(c), false);
});
