# NEXUS v0.1.0 — First Public Open-Source Release

Welcome to the first public open-source release of **NEXUS** — a local-first Personal AI Operating System & Universal Agent Control Plane built with **Tauri 2 (100% Rust backend)**, **React/TypeScript**, and the headless **`nexus-cli`** terminal client.

> **Important Upgrade Notice for Earlier Milestone Users**
> This release resets project versioning from earlier internal milestone tags (`v0.1.0-m1`–`v0.5.0`) to **`v0.1.0`** for our first public open-source launch. If you previously installed an older milestone build, please **download and install `v0.1.0` manually once** so future automatic updates work properly. Your existing `~/.config/nexus/` files and SQLite database remain compatible.

## Highlights (English)

- **Local-First Personal Brain:** Markdown-first memory under `~/.config/nexus/brain/` with hybrid `sqlite-vec` + `FTS5` search and Temporary Chat isolation.
- **Three Agent Archetypes:** Native Agents (smart routing + governed MCP tools), Generative Agents (Asset Variants with pure-Rust EXIF stripping & Cloud Image Transfer Privacy Gate), and External Coding Agents (Codex CLI, Claude Code, Antigravity) with `git worktree` diff approvals.
- **Container Sandbox & Remote Worker (`nexus serve`):** Hardened Docker/Podman isolation (`--cap-drop=ALL`, `--network=none`, `--read-only`, `:ro`/`:rw` mounts), authenticated HTTP/SSE remote worker mode (`nxr_*` token redaction), and `nexus sandbox check`.
- **Scoped Approvals, Audit Log & Budget Guard:** Bounded repeat-approval rules with hard security guardrails (never bypassing `deny`, `delete_file`, `send_email`, `delete_email`, `git push`, or `localOnlyRequests`), redacted filterable audit log (JSON/CSV export), and monthly USD budget caps.
- **Sprint/Backlog Tasks & Proactive Scheduler:** 5-column Kanban board (`To Do`, `In Progress`, `Blocked`, `In Review`, `Done`), Cron schedules, Quiet Hours, Global Quick Bar (`CommandOrControl+Shift+Space`), and local-only Ollama mode.
- **Verified Backups, Safe Restore & Export:** Online SQLite WAL snapshots with SHA-256 `manifest.json` verification (excluding `auth.json`, `worktrees/`, and `cache/`), Zip Slip–safe restore, portable export (`nexus export`), and phrase-guarded Danger Zone reset.
- **Headless CLI (`nexus-cli`):** Scriptable `--json` client sharing `NexusRuntime`, config, DB, Brain, and Approval Gate with zero Tauri dependency.
- **Appearance & Preferences:** Dark Calm Obsidian default + Light/System themes, density/scale/motion controls, and rollback-safe Quick Bar shortcut rebinding.

## Downloads & Verification

- **Desktop App (signed updater bundles):** macOS Universal (`.dmg`, `.app.tar.gz`), Linux (`.deb`, `.AppImage`, `.rpm`), Windows (`.msi`, `-setup.exe`), plus `.sig` files and `latest.json`.
- **Headless CLI (`nexus-cli`):** `nexus-cli-macos.tar.gz`, `nexus-cli-linux-x86_64.tar.gz`, `nexus-cli-windows-x86_64.zip`.
- **Checksums:** Verify CLI archives against `SHA256SUMS.txt`:
  ```bash
  sha256sum -c SHA256SUMS.txt --ignore-missing
  ```

---

## สรุปการปล่อยเวอร์ชันแรก (ภาษาไทย)

ยินดีต้อนรับสู่ **NEXUS v0.1.0** เวอร์ชันโอเพนซอร์สสาธารณะครั้งแรก — ระบบ **Personal AI Operating System & Universal Agent Control Plane** ที่เน้นความเป็นส่วนตัวและเก็บข้อมูลไว้ในเครื่องของคุณเป็นหลัก (local-first) พัฒนาด้วย **Tauri 2 (Rust backend 100%)**, **React/TypeScript** และ **`nexus-cli`**

> **ประกาศสำคัญสำหรับผู้ที่เคยติดตั้งเวอร์ชัน Milestone เก่า (`v0.1.0-m1`–`v0.5.0`)**
> การเปิดตัวสาธารณะครั้งนี้ได้รีเซ็ตเลขเวอร์ชันเป็น **`v0.1.0`** เพื่อให้เริ่มนับเวอร์ชันโอเพนซอร์สอย่างเป็นระเบียบ หากคุณเคยติดตั้งเวอร์ชันเก่าไว้ กรุณา **ดาวน์โหลดและติดตั้ง `v0.1.0` ด้วยตนเองหนึ่งครั้ง** เพื่อรับอัปเดตอัตโนมัติในอนาคตได้ตามปกติ ข้อมูลเดิมใน `~/.config/nexus/` และฐานข้อมูล SQLite ยังใช้งานต่อได้ครบถ้วน

### ฟีเจอร์หลัก
- **Personal Brain ในเครื่อง:** เก็บความจำระยะยาวเป็นไฟล์ Markdown ใน `~/.config/nexus/brain/` ค้นหาแบบผสม `sqlite-vec` + `FTS5` พร้อมโหมด Temporary Chat แยกประวัติ
- **Agent 3 รูปแบบ:** Native Agents (ต่อ MCP tools), Generative Agents (สร้าง/แก้ไขภาพ ลบ EXIF และมี Privacy Gate ก่อนส่งภาพขึ้นคลาวด์), และ External Coding Agents (Codex, Claude Code, Antigravity) ที่แยกงานด้วย `git worktree`
- **Container Sandbox & Remote Worker (`nexus serve`):** รันโค้ดอย่างปลอดภัยด้วย Docker/Podman และรองรับ worker ระยะไกลพร้อมตรวจสิทธิ์และซ่อนโทเคน `nxr_*`
- **ระบบควบคุมความปลอดภัยและงบประมาณ:** Scoped Approvals พร้อมกฎเหล็กที่ห้ามข้าม, Audit Log แบบซ่อนความลับ (ส่งออก JSON/CSV ได้), ตั้งงบรายเดือน และโหมด **Local-only (Ollama)** ที่ตัดการส่งข้อมูลออกคลาวด์
- **Tasks Board, Backup & Restore:** กระดาน Kanban 5 คอลัมน์, สำรองข้อมูลพร้อมตรวจ SHA-256 (ไม่รวม `auth.json`), กู้คืนแบบปลอดภัย และส่งออกข้อมูลได้
- **Headless CLI (`nexus-cli`):** ใช้งานผ่านเทอร์มินัลรองรับ `--json` โดยใช้แกนหลักและระบบความปลอดภัยเดียวกับแอป Desktop

### การตรวจสอบไฟล์ดาวน์โหลด
สามารถตรวจสอบความถูกต้องของไฟล์ `nexus-cli` เทียบกับ `SHA256SUMS.txt` ได้ด้วยคำสั่ง:
```bash
shasum -a 256 -c SHA256SUMS.txt --ignore-missing   # macOS
sha256sum -c SHA256SUMS.txt --ignore-missing       # Linux
```
