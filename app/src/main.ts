import { mount } from "svelte";
import App from "./App.svelte";
import UtilityWindow from "./UtilityWindow.svelte";
import { language } from "./strings";
import { windowUtility } from "./utilities";
import "./app.css";

// A utility's own window shows only that utility.
document.documentElement.lang = language;
const target = document.getElementById("app")!;
windowUtility().then((utility) => {
  if (utility) mount(UtilityWindow, { target, props: { utility } });
  else mount(App, { target });
});
