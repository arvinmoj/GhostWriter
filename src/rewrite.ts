import type { InstructionList } from "./api.ts";
import type { Page } from "./page.ts";

export function bindInstructions(page: Page, syncSelection: (path: string) => void) {
  const { api, el, input, button, text, options, changed, action, ask } = page;
  const fileList = el<HTMLSelectElement>("instruction-list");
  const editor = el<HTMLTextAreaElement>("instruction-text");
  const name = input("instruction-name");
  const named = (value: string) => /\.md$/i.test(value) ? value : `${value}.md`;
  let list: InstructionList | undefined;
  let editing: string | null = null;
  let savedText = "";
  let readable = false;
  const dirty = () => readable && editor.value !== savedText;
  const discard = async () => !dirty() || await ask("Discard the unsaved instruction text?", "Discard text");

  function render() {
    const selected = list?.selected_name ?? null;
    const entries: [string, string][] = list?.files.map(({ name }) => [name, name]) ?? [];
    if (list && selected === null) entries.unshift(["", `Selected file: ${list.selected}`]);
    if (editing && !entries.some(([value]) => value === editing)) entries.unshift([editing, `${editing} (missing)`]);
    options("instruction-list", entries, editing ?? "");
    text("active-instruction", selected ?? list?.selected ?? "Not loaded");
    const file = list?.files.find((item) => item.name === editing);
    const protectedFile = !file || file.link || file.name.toLowerCase() === "default.md";
    fileList.disabled = !list;
    editor.disabled = !readable;
    button("save-instruction").disabled = !dirty();
    button("select-instruction").disabled = !file || editing === selected;
    button("delete-instruction").disabled = protectedFile || editing === selected;
    button("rename-instruction").disabled = protectedFile || !name.value.trim();
    button("create-instruction").disabled = !list || !name.value.trim();
    button("reset-default-instruction").disabled = !list;
  }

  async function open(next: string | null) {
    editing = next;
    editor.value = savedText = "";
    readable = false;
    render();
    const result = await api.readInstruction(editing);
    editor.value = savedText = result.content;
    readable = true;
    render();
  }

  function apply(next: InstructionList) {
    list = next;
    syncSelection(next.selected);
    render();
  }

  fileList.onchange = async () => {
    const next = fileList.value || null;
    if (!await discard()) { fileList.value = editing ?? ""; return; }
    void action(() => open(next));
  };
  editor.oninput = () => { button("save-instruction").disabled = !dirty(); changed("instruction_text"); };
  name.oninput = render;
  button("save-instruction").onclick = () => void action(async () => {
    await api.saveInstruction(editing, editor.value);
    savedText = editor.value;
    render();
    text("action-status", "Instruction saved.");
  }, { mapField: (field) => field === "content" ? "instruction_text" : field });
  button("create-instruction").onclick = async () => {
    if (!await discard()) return;
    const target = name.value.trim();
    void action(async () => {
      apply(await api.createInstruction(target, "Rewrite the selected text for clarity.\n"));
      name.value = "";
      await open(named(target));
    }).then(() => { if (readable && editing === named(target)) editor.focus(); });
  };
  button("rename-instruction").onclick = () => void action(async () => {
    const target = name.value.trim();
    const next = await api.renameInstruction(editing!, target);
    editing = named(target); // Keep the text draft attached to the renamed file.
    name.value = "";
    apply(next);
  });
  button("delete-instruction").onclick = async () => {
    if (!await ask("Delete this instruction file and discard any edits to it?", "Delete file")) return;
    void action(async () => {
      const next = await api.deleteInstruction(editing!);
      apply(next);
      await open(next.selected_name);
    });
  };
  button("select-instruction").onclick = () => void action(async () => {
    apply(await api.selectInstruction(editing!));
    text("action-status", "Instruction selected for rewriting.");
  });
  button("reset-default-instruction").onclick = async () => {
    if (!await ask("Replace default.md with the built-in instruction?", "Replace")) return;
    void action(async () => {
      await api.resetDefaultInstruction();
      if (editing === "default.md" || !list?.files.some((file) => file.name === "default.md")) {
        apply(await api.listInstructions());
      }
      if (editing === "default.md" || (editing === null && list?.selected_name === "default.md")) await open("default.md");
      text("action-status", "Default instruction restored.");
    });
  };
  render();
  return {
    dirty,
    visit() {
      if (list) return;
      void action(async () => {
        const next = await api.listInstructions();
        apply(next);
        await open(next.selected_name);
      });
    },
  };
}
