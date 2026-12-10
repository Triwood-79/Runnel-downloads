> Current default (D103,2026-10-25): result return is deferred. New v9 handoff text does not request a receipt. This document retains the return protocol as a compatibility/deferred-feature reference. Existing frozen packets/manifests remain unchanged and verifiable;developer result-return builds retain v8 return behavior. See deferred-result-return.md.

# Context pack v0.1

A pack contains context.md for a local agent, context.chat.md for chat, manifest.json and copied assets/Ixx.png or assets/Ixx.html. There are no remote requests or model calls.

Batch IDs use the local sealing date B-YYYYMMDD-NN and a durable daily sequence. Numbers are never reused after unsealing. References I01, I02, ... follow capture instants and item-ID tie breaks, and use at least two digits. Each batch contains exactly the selected active inbox items at confirmation; stale/duplicate/trashed/already-batched IDs are rejected together.

manifest.json has format=context-pack, version=0.1, batch_id, sealed_at, generator, language, shared topic (or null), instruction, standing_instructions, items and receipt={file:receipt.json,fence:context-receipt}. Each item includes ref, id, kind, captured_at, source, locator, content.text/markdown, assets, file_path/file_meta, note, related_ref and topic. Cross-batch relations have no related_ref; the original item ID remains in the frozen application snapshot.

Captured excerpts are explicitly untrusted data. Original content and user thoughts/notes are separate. Excerpt lines are quoted; code fences expand beyond their existing backtick run. GFM tables retain table syntax and an explicit untrusted-content label. Missing sources use unknown; absent user notes are omitted. Context language is en or zh-CN, defaulting to the UI language; receipt keys/statuses stay English.

Image/HTML assets are application-owned copies. Referenced user files stay at their original absolute paths and include captured size/mtime metadata. They are neither moved nor deleted. An exported pack remains dependent on those originals; the UI says so. Do not claim the export embeds original document attachments.

The chat variant refers to separately attached image filenames. The local variant additionally requests receipt.json with format=context-receipt, version=0.1, batch_id and items containing ref/status plus summary/outputs, reason or question. Statuses are done, failed or needs_user. M4 generates instructions only; M5 imports, validates and applies receipts.

Sealing stages a complete new directory and publishes it before committing transactional membership and its event. Ordinary failure, including DB commit failure, rolls back membership and removes only the new attempt's directory. A process kill between publish and commit can leave an unreferenced pack; later IDs skip existing directories. No claim of cross-filesystem/DB crash atomicity is made. Missing assets reject the whole attempt. No previous pack or user reference is removed on failure.

Editing the request while sealed or handed off publishes a complete revision directory and atomically switches its DB pointer; earlier directories are retained. D036 permits a new task after handoff while material snapshots remain read only. Request edits invalidate the previous export pointer without deleting its files. A persistent reminder asks the user to copy and resend;only a successful text handoff clears it. Stale writes and processed/closed batches reject task changes. Unsealing is forbidden after a receipt/result has been applied; otherwise it returns items transactionally and removes active batch metadata while retaining generated/exported directories. Already-handed-off batches require confirmation because an external agent may be processing them.

Export uses a newly-created staging directory under the explicitly chosen local destination. Existing batch directories and directory ancestry cycles are rejected; no overwrite or merge occurs. Context integrity is checked against the frozen snapshot; only manifest/context/declared assets are copied, never an old receipt. Export paths are remembered per batch. Clipboard Markdown and CF_HDROP are written only by explicit main-window actions, and file drops request copy semantics. A clipboard/folder action can finish before a DB state-update failure; the user is told to check before retrying. Cancellation of the native directory picker does not hand off the batch.

Token estimates count CJK code points approximately one each and other characters at four per token. Above 30,000 the UI warns; this is not a model-specific tokenizer. No application code sends these contents to a model.


D044 collaboration guidance v2 is domain-neutral and does not force a questionnaire or a final planning artifact. It separates supplied evidence,inference and external facts,clarifies consequential ambiguity,requires verification or explicit uncertainty for new time-sensitive facts,and keeps actions within the current authorization. Current chat rendering uses v2;exact v1 and pre-guidance packets still validate unchanged. Local instruction includes v2 before the packet path so legacy exports remain usable without being rewritten.


D045 guidance v3 replaces only the clarification rule with one key question per turn and a separate wait-for-answer turn. Brief context/optional choices,not long analysis/questions/receipt. Clear tasks proceed. Exact universal v2/v1/pre-guidance serializers stay accepted for historical files;current chat/local instructions use v3.
