# Deferred result-return workflow

Status: deferred by the user's explicit decision on2026-10-25 (D103).

## Why it is deferred

The collection tool carries selected materials and the user's intent to AI. Subsequent work belongs to the user's AI workflow and second brain. Requiring a return record adds a step with no demonstrated daily value. Revisit only after personal use or user feedback identifies a concrete need; no scheduled reactivation or promotion is implied.

## What is preserved

Result-reply parsing, guarded preview/explicit Apply, per-material manual entry, local result discovery, saved status/summary/output locations, file/dependency verification, recoverable cleanup/return/reports, tests and all historical user records. Checkpoint224 before deferral is commit e4f8cb7da7dd80671b2c7a81ae8496ab9989e2ea, with verified full-history bundle snapshots/reservoir-e4f8cb7da7dd.bundle (SHA2568b18d074ef438a1e2531ccaf4fba26560b7a937789f26bf445e8878c77df77e1). This is source recovery evidence, not an installer or user-data backup.

## Current default

No result panels/badges/waiting notice, receipt polling thread or startup cleanup finalization. Original collect/seal/edit/copy/export/confirm/undo/material/history paths remain. No database migration, deleting results, resetting lifecycle states or editing frozen/exported packets. Old applied results are displayed as Sent but remain stored. Current chat projection/new v9 packs omit generated receipts; local instructions explicitly override old receipt requirements. Compatibility manifest descriptors remain dormant. User-authored text mentioning receipts remains verbatim.

## Future restoration

1. Obtain a concrete need and the user's decision to restore it.
2. Start from retained code; build with cargo build --locked --offline -p reservoir-desktop --features result-return. The same native capability controls the UI and monitor. Do not add a user-facing switch without an actual need.
3. Run default workspace tests and result-return core/native checks plus the retained UI regressions, verify legacy/new packet compatibility and real-client behavior.
4. Recheck wording, discovery coverage, explicit Apply, original-file protection and recoverable cleanup before a release. Preserved tests are evidence of prior development, not a guarantee of later compatibility.

Do not rewrite user records/packs to activate this feature. New packet versions remain compatible in either mode. Installer refresh, real-client/Windows10/resource gaps and M7 retain their separate acceptance boundaries.
