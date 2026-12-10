import { create } from "zustand";
import { getSnapshot, savePreferences, type AppSnapshot, type Settings } from "./api";
type AppStore = { snapshot?: AppSnapshot; error: boolean; busy: boolean; refresh: () => Promise<void>; save: (patch: Partial<Settings>) => Promise<boolean> };
export const useAppStore = create<AppStore>((set, get) => ({
  error: false, busy: false,
  refresh: async () => { try { set({ snapshot: await getSnapshot(), error: false }); } catch { set({ error: true }); } },
  save: async (patch) => {
    const current = get().snapshot;
    if (!current || get().busy) return false;
    set({ busy: true, error: false });
    try { set({ snapshot: await savePreferences({ ...current.settings, ...patch }, patch.currentTopic === undefined), busy: false }); return true; }
    catch { set({ error: true, busy: false }); return false; }
  },
}));
