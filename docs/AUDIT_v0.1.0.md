# NEXUS v0.1.0 — ผลตรวจ Release และ SRS วันที่ 31 ธันวาคม 2026

**ยังไม่ผ่าน P0** ที่ commit `1bf1baf1ac901abf5a33ec728d7ee81a1dd8750a` บน main และ tag v0.1.0 การดาวน์โหลดเองกับการอัปเดตในแอปให้ผลต่างกัน ควรหยุดแนะนำการอัปเดตอัตโนมัติบน macOS จนกว่าจะแก้ manifest และตรวจซ้ำ

## 1. หลักฐานจากไฟล์เผยแพร่

[GitHub Release](https://github.com/phatysddev/nexus/releases/tag/v0.1.0) เป็น Latest ที่เผยแพร่แล้ว ไม่ใช่ draft หรือ prerelease [Release workflow](https://github.com/phatysddev/nexus/actions/runs/51780862531) ผ่าน แต่ [CI ของ commit เดียวกัน](https://github.com/phatysddev/nexus/actions/runs/51780855933) ล้มเหลวทั้งสามระบบ งานใน `.github/workflows/release.yml` ไม่ได้รอผล CI

| สิ่งที่ตรวจ | ผล |
|---|---|
| ดาวน์โหลดไฟล์แนบ 21 รายการ | SHA-256 ตรงกับ digest ของ GitHub ทั้งหมด ส่วน SHA256SUMS.txt ครอบคลุมเฉพาะ CLI ทั้ง 3 ไฟล์และตรวจผ่าน |
| ตรวจลายเซ็น Tauri ด้วย pubkey ใน apps/desktop/src-tauri/tauri.conf.json และ minisign-verify | ผ่าน 6/6 สำหรับ rpm, deb, AppImage, exe, msi และ universal.app.tar.gz |
| [latest.json สาธารณะ](https://github.com/phatysddev/nexus/releases/latest/download/latest.json) | ตรงกับไฟล์แนบแบบ byte-for-byte ระบุ 0.1.0 มี 11 entries โดย Linux 4 และ Windows 3 ตรงกับชื่อไฟล์ เวอร์ชันและลายเซ็น |
| macOS updater | **เสียทั้ง 4 entries** ได้แก่ darwin-aarch64, darwin-x86_64 และทั้งสองแบบลงท้าย -app ชี้ [v0.5.0](https://github.com/phatysddev/nexus/releases/download/v0.5.0/NEXUS_universal.app.tar.gz) ซึ่งตอบ HTTP 404 และ signature ไม่ตรงกับ .sig ของ v0.1.0 |
| macOS desktop ใน tar.gz | Info.plist ระบุ 0.1.0 มี arm64 และ x86_64 แต่ codesign --verify --deep --strict ไม่ผ่าน ตัว executable รายงาน ad hoc และไม่มี Team ID จึงยังรับรองการติดตั้งผ่าน Gatekeeper ไม่ได้ ผลนี้ไม่ได้ตรวจตัว DMG โดยตรง |
| macOS CLI | เป็น arm64 เท่านั้น รัน --version ได้ nexus 0.1.0 ควรระบุสถาปัตยกรรมบนหน้าดาวน์โหลดหรือเพิ่ม Intel build |

## 2. รายการแก้ก่อนผ่าน P0

1. **Updater** สร้าง metadata ใหม่จากไฟล์ของ tag เดียวกัน ใช้ [แพ็กเกจ macOS v0.1.0](https://github.com/phatysddev/nexus/releases/download/v0.1.0/NEXUS_universal.app.tar.gz) และ .sig คู่กันทั้ง 4 จุด เพิ่มด่านตรวจ 11 entries หลังรวมไฟล์ทุก OS ตรวจ HTTP, version, signature และทดลองอัปเดตจากรุ่นทดสอบที่ต่ำกว่า 0.1.0 แยกจากผู้ใช้ milestone รุ่นเลขสูงกว่าที่ต้องติดตั้งเอง
2. **งบประมาณเริ่มต้น** CLI ที่เผยแพร่จริงในโปรไฟล์ว่างคืน capUsd และ remainingUsd เป็น null ทั้ง OpenAI และ Gemini แม้ budget.enabled เป็น true เพราะ monthlyUsd เป็น {} ใน config/loader.rs และ config/schema.rs:1187 มีเทสต์ default_budgets_are_unset_and_legacy_numeric_caps_load_cleanly ยืนยันพฤติกรรมนี้ หากยึด SRS ให้กำหนด 40/10 USD สำหรับผู้ใช้ใหม่ ทดสอบทั้ง CLI และ Desktop โดยรักษาค่าที่ผู้ใช้เดิมตั้งเอง ระหว่างนี้ควรแจ้งให้ตั้งงบก่อนใช้คลาวด์
3. **CI และ Git worktree** Ubuntu ผ่าน 366 ล้ม 1, macOS ผ่าน 367 ล้ม 1, Windows ผ่าน 344 ล้ม 6 ในชุด core แต่ละระบบข้าม 1 รายการ ทั้งหมดล้มที่ tools/coding/tests.rs:343 หลัง approve_once ทำซ้ำในเครื่องได้ด้วย HOME ชั่วคราวที่มี global Git filter ชื่อ auditfixture และ clean = cat แม้ repo ทดสอบไม่ได้ใช้ filter นั้น เพราะ orchestrator/worktree.rs:93 ตรวจทุก scope ที่ Git เห็น ควรแยก fixture ที่ config สะอาดออกจากกรณีทดสอบปฏิเสธ filter และคงการป้องกันไว้ ระบุสาเหตุให้ผู้ใช้เห็นก่อนขออนุมัติ
4. **Windows เพิ่มอีก 5 เทสต์** ตรวจ repo_root_schema_is_in_sync ด้วยการเทียบ schema บน Windows, worker_uses_only_registered_root_or_tracked_worktree พบ Git worktree failed, command_approval_output_is_fenced_in_the_next_general_chat_turn อ่าน index 0 จากรายการว่าง ส่วน emergency_stop_revokes_pending_create_and_command และ shell_denies_unsafe_commands_and_executes_approved_command_only หา executable ใน trusted directory ไม่พบ ต้องแก้ fixture หรือ platform lookup ตามผลรันจริง ข้อผิดพลาดเกิดก่อนยืนยันการหยุดคำสั่ง จึงยังสรุปไม่ได้ว่า Emergency Stop เสีย
5. **ก่อนประกาศรองรับทุก OS** ผูกการเผยแพร่กับ CI ที่ผ่านบน commit ตรงกัน ตรวจ OS signing แยกจาก Tauri signature ทดสอบติดตั้ง เปิดแอป ปิดลง tray เปิดใหม่และอัปเดตในเครื่องสะอาดทั้งสาม OS

## 3. เทียบ [SRS](SRS.md) หมวด 1–5

เส้นทาง Rust ด้านล่างอ้างจาก crates/nexus-core/src ส่วน UI อ้างจาก apps/desktop/src/features คำว่า “เทสต์ผ่าน” หมายถึงขอบเขตที่ทดสอบด้วย fixture หรือ local server คำว่า “พบโค้ด” ยังต้องยืนยันพฤติกรรมปลายทาง

| ข้อกำหนด | หลักฐานและข้อจำกัด |
|---|---|
| 1, 5 สถาปัตยกรรม Desktop และ CLI | พบ Rust core, Tauri shell, React และ Axum ชื่อ invoke แบบ literal ใน lib/tauri.ts ตรงกับ generate_handler! ทั้ง 132 คำสั่ง ยังไม่ได้ตรวจ DTO ทุกชุดผ่าน WebView |
| 2.1 Markdown และความจำข้ามโมเดล | storage/brain_store.rs, brain_index.rs และ tests/brain_semantic_e2e.rs ผ่านการค้นตาม scope และส่งบริบทให้ chat/planner ยังไม่สลับบัญชีผู้ให้บริการจริง |
| 2.1 Temporary Chat | เทสต์แยกประวัติและกันเขียน Brain/Tasks ผ่าน ดู services/chat_service.rs และ tools/phase2a_tests.rs |
| 2.1 sqlite-vec + FTS5 | มีเทสต์ semantic และ watcher ผ่าน โปรไฟล์จริงที่ยังไม่มี embedding ใช้ FTS5 fallback พบข้อความที่ใส่ไว้ มี vectorChunks 0 |
| 2.2 Registry และสาม wizard | storage/agent_store.rs:134 ไม่สร้าง agent เริ่มต้น CLI คืน [] มี starter templates และ AgentsView.tsx เปิด AgentStudioView พร้อม Test & Preview ไม่พบ wizard 4 ขั้นตาม SRS สำหรับทั้งสามประเภท |
| 2.2 Native และ Google | mcp/client.rs มี stdio JSON-RPC และ mcp/google_live.rs มี transport จริงพร้อม HTTP mock โปรไฟล์ใหม่ Gmail, Sheets, Drive, Calendar เป็น mock และ synthetic ทั้งหมด ไม่พบการใช้ rmcp SDK ตามหมวด 5 |
| 2.2 External outbound และ isolation | orchestrator/adapter.rs, process.rs, isolation.rs, worktree.rs มี detection, stream, timeout, stop และขอบเขต read-only/worktree/workspace พบปัญหา filter ตามข้อ 2 ยังไม่ได้รัน Codex, Claude Code, Antigravity จริง |
| 2.2 Inbound และ Remote | bridge/server.rs มี Axum assigned tasks, progress, artifacts และ stop เทสต์ auth และ bridge/remote.rs รอบส่งงาน SSE ยกเลิก diff และ approval ผ่าน ไม่พบ rmcp server สำหรับ IDE |
| 2.2 Generative และ variants | services/artifact_service.rs, image_sanitizer.rs มี reference, variants และ approval โอนภาพ เทสต์ตรวจไฟล์และลบ EXIF PNG/JPEG ผ่าน ยังไม่ยืนยันผลด้านสไตล์จากโมเดลจริง |
| 2.3 Tray และ cron | src-tauri/src/tray.rs, scheduler/cron.rs, services/overview_service.rs มีงานตามเวลาและ calendar reminders เทสต์ persistence ผ่าน ยังไม่ลองปิดหน้าต่างรอรับงาน |
| 2.3 Event triggers | storage/brain_watcher.rs ทำดัชนีใหม่ ไม่พบระบบเรียก agent จาก file event, webhook หรือ receipt event โดยตรง การตั้ง cron ตรวจเป็นรอบทำได้คนละกรณี |
| 2.3 Notifications | เทสต์ quiet hours และ urgent override ผ่าน พบจุดเรียก completed/failed/approval แต่ RuntimeDisconnected พบเฉพาะ enum กับ policy ใน cron.rs ยังไม่ยืนยันการส่งเหตุเร่งด่วนและ OS delivery |
| 2.4 Tasks และ Projects | storage/task_repo.rs, services/task_service.rs และ features/tasks มี sprint/backlog, สถานะ Kanban และ project binding มีแผน parallel external และสรุปผล ยังไม่พบหลักฐาน dispatch แผนเดียวให้ทั้ง Native/External/Generative ผ่าน dispatcher.rs |
| 2.5 Autonomy | พบ Manual/Adaptive/Autonomous ใน schema และ registry แต่ไม่พบการใช้ autonomy_level ตัดสินสิทธิ์ใน mcp/policy.rs หรือ governance ต้องทดสอบเปรียบเทียบ action เดียวกันทั้ง 3 โหมดก่อนอ้างว่าบังคับต่างกัน |
| 2.5 Allow/Ask/Deny และ Inbox | mcp/policy.rs, governance/scoped.rs, services/tool_service.rs มีการทดสอบขออนุมัติ ปฏิเสธ และใช้ซ้ำแบบจำกัด พบ pending_approval_items ใน Overview และ UI approvals ยังไม่ได้กดตรวจ Data Preview ทุกแบบ |
| 2.5 ขีดจำกัดและบัญชี | storage/usage_repo.rs และ services/chat_service.rs มี usage, max tool calls, cost และ deadline แบบ optional เทสต์ limits ผ่าน ขาดเพดานเริ่มต้นตามข้อ 2 |
| 2.5 Stop และ Audit | services/runtime_service.rs มีเทสต์ยกเลิก token งาน SQLite และ pending approval ผ่านในเครื่อง พบ audit_repo และ AuditLogPanel ข้อยกเว้น Windows ตามข้อ 2 |
| 2.6 Config และ auth | config/loader.rs รองรับ paths, JSONC, env และ schema โปรไฟล์แยกใช้ NEXUS_CONFIG_DIR และ auth.json เป็น 0600 พบ reload เมื่ออ่าน settings แต่ไม่พบ notify watcher สำหรับ config ที่อัปเดต router และ cron ขณะรัน |
| 2.6 Redaction | config/redact.rs และเทสต์ error, log, audit, export ผ่านในกรณีที่ทดสอบ ยังไม่รับรองทุกข้อความใน UI |
| 3 Story 1 My Subscription | user_stories_e2e.rs ผ่าน receipt/THB และ Sheets approval ด้วย synthetic ยังต้องตรวจ citation chips ตารางจริง execution summary และ monthly/trial alerts ด้วยบัญชีทดสอบ |
| 3 Story 2 Security Audit | เทสต์ parallel read-only, dedup และหยุดรอ Sheets ผ่านด้วย adapter จำลอง ยังต้องตรวจ timeline, severity, preview และปลายทางจริง |
| 3 Story 3 Pixel Gen Style | เทสต์ prompt, image, artifact, usage ผ่านด้วย WireMock โปรไฟล์ว่างไม่มี pixel-gen-style.md หรือ game-art-bible.md ต้องเตรียมข้อมูลและตรวจ Chat preview กับ Budget HUD จริง |
| 4 Routing 6 tiers | config/schema.rs:571 ใช้ Option และโปรไฟล์ใหม่ไม่มี model map ตามตาราง SRS ค่า DEFAULT_IMAGE_MODEL เป็น openai/gpt-image-2.5-sunburst ส่วน gpt-image-1 ถูกกำหนดเป็น retired ต้องตกลงสเปกและทดสอบ model IDs ที่ใช้งานได้ |
| 4 Downgrade และ failover | providers/router.rs เทสต์ 75% planning → primary, 90% หยุด background และลด chat, 429/5xx fallback เมื่อกำหนด provider และงบ ผ่าน มีกรณี model override ข้าม tier downgrade |
| 4 Prompt caching | services/chat_service.rs จัด system prefix และบันทึก cached usage มีเทสต์ schema prefix ยังไม่ได้วัด cache hit กับ provider จริง |
| 5 Sandbox และ Runtime | orchestrator/sandbox.rs เทสต์ Docker flags, mounts, path denial และ cleanup hook ผ่าน มี services/doctor.rs ยังไม่ทดสอบ Docker/Podman daemon และ worker ต่างเครื่อง |
| 5 หน้าจอ | พบ Chat, Knowledge, Overview, Settings profile/preferences/providers/storage/about, diagnostics, themes และ audit log ใน frontend ผ่าน build ยังไม่ยืนยันภาพ Dark/Light/System และ interaction จริง |
| 5 Backup, restore, export | CLI จริงสร้าง archive กู้ Markdown ที่แก้ไขกลับได้ เก็บ auth สร้าง safety snapshot และ reindex 1 chunk ตรวจ export 7 ไฟล์ไม่มี auth.json เทสต์ manifest, rollback, traversal และ retention ผ่าน ยังไม่ได้รอ scheduled backup จริง |

## 4. วิธีตรวจซ้ำ

- ใช้ `gh release download v0.1.0` ในโฟลเดอร์ว่าง เทียบ digest จาก `gh api repos/phatysddev/nexus/releases/tags/v0.1.0` และรัน `shasum -a 256 -c SHA256SUMS.txt` บน macOS ตรวจ signature ด้วย public key ที่ decode จาก Tauri config เทียบกับไฟล์ .sig ที่ decode จาก base64 แล้วตรวจ URL และ signature ใน manifest แยกกัน
- บน macOS ARM ใช้ CLI จาก archive กับ `export NEXUS_CONFIG_DIR="$(mktemp -d)"` ใน shell ใหม่ ทดสอบ `./nexus --json budget`, `agents list`, `tasks list`, `approvals list` เพิ่ม Markdown ทดสอบใน brain/personal แล้วใช้ brain reindex, brain search, backup create/list, restore เฉพาะโปรไฟล์ชั่วคราว และ export
- `cargo test --workspace` ผ่าน 400 ล้ม 0 ข้าม 1 ซึ่งเป็น benchmark วัด latency รวม CLI integration 10, core unit 368, core integration 17 และ desktop 5 เทสต์ในเครื่องแยกจากผล CI และการจำลอง Git filter ที่ตั้งใจให้เกิดข้อผิดพลาด
- `pnpm --dir apps/desktop exec tsc --noEmit` และ `pnpm --dir apps/desktop build` ผ่าน
- `cargo clippy --workspace --all-targets -- -D warnings` และ `cargo check --workspace` ผ่านบน macOS
