// The rows chosen together in the sidebar: a click with Ctrl (⌘ on a Mac)
// adds a row to them or takes it out, one with Shift takes all rows from
// the one chosen last to this one, as they stand in the sidebar. What is
// chosen is then closed, pinned or moved as one, from the menu of any of
// them or with the key that closes a tab. A row is a tab, a page of a
// split, or a folder, which stands for the tabs in it. Only of the space
// in front, and no favorites or what a smart folder got from its source.
import { useCallback, useEffect, useRef, useState } from "react";
import { IS_MAC, onClearSelection, send, type Folder, type SidebarNode, type Space, type TabItem, type UiState } from "./bridge";

export interface Selection {
  /** The tabs and folders chosen; the same set until it changes. */
  ids: ReadonlySet<string>;
  /** Row `id` joins the chosen ones, or leaves them. */
  toggle: (id: string) => void;
  /** All rows from the one chosen last (else the tab in front) to `id`, as the sidebar shows them; without such a row, as `toggle`. */
  extend: (id: string) => void;
  /** Nothing is chosen any more. */
  clear: () => void;
  /**
   * A click on row `id`: with Ctrl (⌘ on a Mac, where Ctrl and a click open
   * the menu) or Shift it chooses the row and the answer is true. Any other
   * click lets go of what is chosen and is the row's own.
   */
  click: (e: React.MouseEvent, id: string) => boolean;
}

const NONE: ReadonlySet<string> = new Set();

/** Every row of `space` that can be chosen, as the sidebar orders them: the pinned tabs and folders, each folder before what is in it, then Today. */
function rows(space: Space | undefined): (TabItem | Folder)[] {
  if (!space) return [];
  const out: (TabItem | Folder)[] = [];
  const walk = (nodes: SidebarNode[]) => {
    for (const n of nodes) {
      out.push(n);
      if (n.kind === "folder") walk(n.children);
    }
  };
  walk(space.pinned);
  return [...out, ...space.today];
}

const isFolder = (row: TabItem | Folder): row is Folder => "children" in row;

/** The tabs in folder `folder`, those of its folders too. */
function tabsIn(folder: Folder): TabItem[] {
  return folder.children.flatMap((n) => (n.kind === "folder" ? tabsIn(n) : [n]));
}

/** What is chosen in `space`, in the order of the sidebar: the tabs, a chosen folder's among them, each once; and the folders themselves. */
export function chosen(space: Space | undefined, ids: ReadonlySet<string>): { tabs: TabItem[]; folders: Folder[] } {
  const all = rows(space).filter((r) => ids.has(r.id));
  const tabs = new Map<string, TabItem>();
  for (const r of all) for (const tab of isFolder(r) ? tabsIn(r) : [r]) tabs.set(tab.id, tab);
  return { tabs: [...tabs.values()], folders: all.filter(isFolder) };
}

/**
 * The rows chosen in this sidebar. They are forgotten when another tab or
 * space comes to the front, and one that is gone is chosen no longer. The
 * app is told the chosen tabs: its key for closing a tab closes them.
 */
export function useSelection(state: UiState | null): Selection {
  const [ids, setIds] = useState<ReadonlySet<string>>(NONE);
  const anchor = useRef<string | null>(null);
  const space = state?.sidebar.spaces.find((s) => s.id === state.active_space);
  const front = useRef<string | null>(null);
  front.current = state?.active_tab ?? null;

  const clear = useCallback(() => {
    anchor.current = null;
    setIds((was) => (was.size === 0 ? was : NONE));
  }, []);
  const toggle = useCallback((id: string) => {
    anchor.current = id;
    setIds((was) => {
      const next = new Set(was);
      if (!next.delete(id)) next.add(id);
      return next;
    });
  }, []);
  const extend = useCallback((id: string) => {
    // The rows on the page, top to bottom: what a closed folder or the hidden pinned tabs hold is not among them.
    const shown = [...document.querySelectorAll<HTMLElement>("[data-select]")].map((el) => el.dataset.select!);
    const a = shown.indexOf(anchor.current ?? front.current ?? "");
    const b = shown.indexOf(id);
    if (a < 0 || b < 0) return toggle(id);
    const run = shown.slice(Math.min(a, b), Math.max(a, b) + 1);
    setIds((was) => new Set([...was, ...run]));
  }, [toggle]);
  const click = useCallback((e: React.MouseEvent, id: string) => {
    if (IS_MAC ? e.metaKey : e.ctrlKey) toggle(id);
    else if (e.shiftKey) extend(id);
    else {
      clear();
      return false;
    }
    return true;
  }, [toggle, extend, clear]);

  // The app closed what was chosen (its key, the menu): a pinned tab stays in its list, and is chosen no longer.
  useEffect(() => onClearSelection(clear), [clear]);
  // Another tab or space in front: what was chosen belonged to the view before.
  const view = `${state?.active_space}/${state?.active_tab}`;
  useEffect(clear, [view, clear]);
  // A tab or folder that is gone is chosen no longer.
  useEffect(() => {
    const there = new Set(rows(space).map((r) => r.id));
    setIds((was) => {
      const kept = [...was].filter((id) => there.has(id));
      return kept.length === was.size ? was : kept.length === 0 ? NONE : new Set(kept);
    });
  }, [space]);
  const tabs = chosen(space, ids).tabs.map((x) => x.id).join(" ");
  useEffect(() => {
    void send({ cmd: "select_tabs", ids: tabs ? tabs.split(" ") : [] });
  }, [tabs]);
  return { ids, toggle, extend, clear, click };
}
