import { mount } from "svelte";
import IconSprite from "./IconSprite.svelte";
import App from "./App.svelte";
import UtilityWindow from "./UtilityWindow.svelte";
import { windowUtility } from "./utilities";
import "./app.css";

// A utility's own window shows only that utility.
const target = document.getElementById("app")!;
mount(IconSprite, { target });
windowUtility().then((utility) => {
  if (utility) mount(UtilityWindow, { target, props: { utility } });
  else mount(App, { target });
});
