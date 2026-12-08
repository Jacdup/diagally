import { ask } from "@tauri-apps/plugin-dialog";
import { s } from "./strings";

/** The message shown at the bottom of the window, settable from anywhere. */
export const notice = $state({ message: "", error: false });

export function say(message: string) {
  notice.message = message;
  notice.error = false;
}

export function report(error: unknown) {
  notice.message = String(error);
  notice.error = true;
}

/** Asks before a risky step. `action` names the button that goes ahead: never `s.cancel`. */
export const confirm = (message: string, action: string, title = action) =>
  ask(message, { title, kind: "warning", okLabel: action, cancelLabel: s.cancel });
