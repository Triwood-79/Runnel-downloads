import { invoke } from "@tauri-apps/api/core";
export type Hotkeys = { selected: string; annotated: string; screenshot: string; thought: string };
export type Settings = { language: "system" | "en" | "zh-CN"; theme: "system" | "light" | "dark"; paused: boolean; currentTopic: string; autostart: boolean; restoreClipboard: boolean; selectionToolbar: boolean; dimBackground: boolean; browserContextMenu: boolean; captureUiVersion: number; excludedApps: string[]; hotkeys: Hotkeys; handoffMode: "chat" | "local"; packLanguage: "system" | "en" | "zh-CN"; standingInstructions: string; exportDirectory: string };
export type Source = { app: string; window: string; title: string; url: string; file: string; page: string; section: string };
export type CaptureItem = { returnContext?:{batchId:string;ref:string;status:string;note?:string;outputs:string[]}; id: string; kind: "text" | "image" | "file" | "note"; contentText: string; contentMd: string; htmlPath?: string; imagePath?: string; imageSourceUrl?: string; filePath?: string; note: string; topic: string; source: Source; relatedItemId?: string; enrichState: string; capturedAt: string; updatedAt: string; contentEdited: boolean };
export type ReceiptFile={id:string;batchId:string;kind:"pack"|"export";directory:string;fingerprint:string};
export type AppSnapshot = { onboardingVersion?:number;receiptMonitorVersion?:number; resultReturnEnabled?: boolean; batchApiVersion?: number; settings: Settings; inbox: number; batches: number; recycle: number; items: CaptureItem[]; hotkeyConflicts: string[]; dataDir: string; libraryDirectory?: string; systemLanguage: string; version: string };
export type QuickContext = { item?: CaptureItem; source: Source; previousId?: string; topic: string; returnWindow: number };
export const getSnapshot = () => invoke<AppSnapshot>("get_snapshot");
export const savePreferences = (settings: Settings, preserveCurrentTopic: boolean) =>
  invoke<AppSnapshot>("set_preferences", { settings, preserveCurrentTopic });

export type InboxPage = { items: CaptureItem[]; total: number; topics: string[] };
export type ItemEdit = { id: string; expectedUpdatedAt: string; editContent: boolean; contentText: string; contentMd: string; note: string; topic: string; source: Source; relatedItemId: string | null };

export type RequestTemplate = { id: string; name: string; body: string; nameZh: string; bodyZh: string; builtin: boolean };
export type Batch = { id: string; title: string; instruction: string; templateId?: string; state: "sealed" | "copied" | "handed_off" | "receipt_applied" | "closed"; packDir: string; exportDir?: string; createdAt: string; handedOffAt?: string; copiedAt?: string; handoffToken?: string; closedAt?: string; language: string; standingInstructions: string; count: number };
export type BatchEntry = { disposition?:"cleaned"|"returned"; ref: string; item: CaptureItem; result: string; resultNote?: string; outputs: string[] };
export type ReceiptPreview = {batchId:string;requiresBatchConfirmation:boolean;unknownRefs:string[];rows:{ref:string;previous:string;status:string;note:string;outputs:string[];included:boolean}[];token:string};
export type BatchDetail = { batch: Batch; items: BatchEntry[] };
export const templateName = (v: RequestTemplate, zh: boolean) => zh && v.nameZh ? v.nameZh : v.name;
export const templateBody = (v: RequestTemplate, zh: boolean) => zh && v.nameZh ? v.bodyZh : v.body;

export type Verification={batchId:string;token:string;rows:{ref:string;state:"ready"|"manual"|"blocked"|"pending";reason:string;outputs:{location:string;state:string;reason:string;fingerprint:string}[]}[]};

export type CleanupSelection={cleanRefs:string[];manualRefs:string[];returnRefs:string[]};
export type CleanupPreview={batchId:string;token:string;cleaned:number;returned:number;fileCount:number;bytes:number;report:string};
export type CleanupState={verification:Verification|null;pendingJobs:number;reports:{id:string;batchId:string;content:string;updatedAt:string}[]};
