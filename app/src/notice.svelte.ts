/** The message shown at the bottom of the window, settable from anywhere. */
export const notice = $state({ message: "" });

export function report(error: unknown) {
  notice.message = String(error);
}
