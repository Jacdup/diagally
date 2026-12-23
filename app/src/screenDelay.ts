import { writable } from "svelte/store";
import { refreshDelay } from "./presentation";

export const screenDelay = writable(refreshDelay(localStorage.getItem("screen-delay")));
screenDelay.subscribe(ms => localStorage.setItem("screen-delay", String(ms)));
