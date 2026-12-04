<script lang="ts">
  import { ask } from "@tauri-apps/plugin-dialog";
  import { api } from "./api";
  import { s } from "./strings";

  let { ecu }: { ecu: string } = $props();

  /** Services that only read, or start a session: sent without asking. */
  const READS = ["10", "17", "18", "19", "1A", "21", "22", "23", "3E"];

  let typed = $state("");
  let busy = $state(false);
  let invalid = $state(false);
  /** What was sent, most recent first, with the reply or why there is none. */
  let sent = $state<{ request: string; reply: string; failed: boolean }[]>([]);

  async function send(event: SubmitEvent) {
    event.preventDefault();
    const digits = typed.replace(/\s+/g, "").toUpperCase();
    invalid = !/^([0-9A-F]{2})+$/.test(digits);
    if (invalid) return;
    const request = digits.match(/../g)!.join(" ");
    const changes = !READS.includes(request.slice(0, 2));
    if (changes && !(await ask(s.command.confirm(request, ecu), { title: s.command.confirmTitle, kind: "warning" }))) {
      return;
    }
    busy = true;
    try {
      sent = [{ request, reply: await api.sendCommand(request), failed: false }, ...sent];
      typed = "";
    } catch (error) {
      sent = [{ request, reply: String(error), failed: true }, ...sent];
    } finally {
      busy = false;
    }
  }
</script>

<section class="command">
  <p class="muted small">{s.command.hint}</p>
  <form class="row" onsubmit={send}>
    <input
      class="hex"
      bind:value={typed}
      aria-label={s.command.request}
      aria-invalid={invalid}
      placeholder={s.command.placeholder}
      spellcheck="false"
      autocomplete="off"
    />
    <button class="primary" disabled={busy || !typed.trim()}>{s.command.send}</button>
  </form>
  {#if invalid}<p class="problem small">{s.command.invalid}</p>{/if}
  <ol class="sent">
    {#each sent as entry, i (sent.length - i)}
      <li>
        <code>{entry.request}</code>
        <span class:problem={entry.failed}>{entry.failed ? entry.reply : `→ ${entry.reply}`}</span>
      </li>
    {/each}
  </ol>
</section>
