# คู่มือเปิดตัวย่อย NEXUS v0.1.0 สำหรับผู้ดูแลโอเพนซอร์สมือใหม่

เอกสารนี้สรุปขั้นตอนแบบสั้นและเข้าใจง่ายสำหรับตรวจสอบและปล่อย **NEXUS v0.1.0** บน GitHub (`https://github.com/phatysddev/nexus`)

## 1. สิ่งที่ควรรู้ก่อนกดปล่อย (อธิบายคำศัพท์ง่าย ๆ)
- **Public Repository:** การเปิดให้คนทั่วไปเห็นซอร์สโค้ดได้ จำเป็นเพื่อให้ฟีเจอร์อัปเดตอัตโนมัติ (Auto-Updater) ดาวน์โหลดไฟล์ `latest.json` จากหน้า Releases ได้โดยไม่ต้องล็อกอิน
- **Git Tag (เช่น `v0.1.0`):** เหมือน "ที่คั่นหนังสือ" ที่ปักหมุดไว้บน commit ใด commit หนึ่ง พอเราส่ง tag `v0.1.0` ขึ้น GitHub ระบบจะรู้ทันทีว่าต้องเริ่มสร้างไฟล์ติดตั้ง (`.dmg`, `.deb`, `.AppImage`, `.msi`, `nexus-cli`)
- **GitHub Actions (CI / Release):** คอมพิวเตอร์อัตโนมัติของ GitHub ที่ช่วยรันทดสอบโค้ดและสร้างไฟล์ติดตั้งทั้ง macOS, Linux และ Windows ให้เรา
- **Signing Key (`TAURI_SIGNING_PRIVATE_KEY`):** "ตราประทับลับ" ที่ใช้ยืนยันว่าไฟล์อัปเดตมาจากเราจริง ๆ ห้ามส่งหรืออัปโหลดขึ้น Git เด็ดขาด ให้เก็บไว้ใน **GitHub Secrets** เท่านั้น

## 2. สิ่งที่ควรตรวจบนหน้าเว็บ GitHub
1. **สถานะ Public:** เข้าหน้า Repo → ดูมุมซ้ายบนว่าขึ้นคำว่า `Public` หรือไม่
2. **GitHub Secrets:** เข้า `Settings → Secrets and variables → Actions` → ตรวจว่ามี:
   - `TAURI_SIGNING_PRIVATE_KEY`
   - `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` (เฉพาะกรณีที่ตั้งรหัสผ่านตอนสร้างคีย์)
3. **สิทธิ์ Workflow:** เข้า `Settings → Actions → General → Workflow permissions` → ตรวจว่าอนุญาตให้ Workflow สร้าง/อัปโหลด Release ได้ (โดยไฟล์ `release.yml` ของเราขอสิทธิ์ `contents: write` เฉพาะตอนอัปโหลดไฟล์ไว้แล้ว)
4. **เก็บคีย์ลับส่วนตัวไว้นอกเครื่องให้ปลอดภัย:** ไฟล์ `~/.tauri/nexus.key` ที่ตรงกับ `pubkey` ใน `tauri.conf.json` ควรสำรองเก็บในที่ปลอดภัย (เช่น Password Manager แบบเข้ารหัส) เพราะถ้าหายจะเซ็นอัปเดตเวอร์ชันหน้าให้ผู้ใช้เดิมไม่ได้

## 3. สิ่งที่เกิดขึ้นหลังส่ง `main` และ Tag `v0.1.0`
1. GitHub Actions จะเริ่มรัน **CI** (ตรวจโค้ด/ทดสอบ) และ **Release** (สร้างไฟล์ติดตั้งทั้ง 3 ระบบปฏิบัติการ + `nexus-cli` + `SHA256SUMS.txt` + `latest.json`)
2. ปกติจะใช้เวลาประมาณ **10–25 นาที** ให้ติดตามได้ที่แท็บ **Actions** บน GitHub
3. เมื่อสร้างเสร็จ ให้เข้าไปที่แท็บ **Releases** แล้วตรวจสอบไฟล์แนบ:
   - **macOS:** `.dmg`, `NEXUS_universal.app.tar.gz`, `.sig`
   - **Linux:** `.deb`, `.AppImage`, `.rpm`, `.sig`
   - **Windows:** `.msi`, `-setup.exe`, `.sig`
   - **CLI:** `nexus-cli-macos.tar.gz`, `nexus-cli-linux-x86_64.tar.gz`, `nexus-cli-windows-x86_64.zip` และไฟล์ `.sha256`
   - **อื่น ๆ:** `latest.json` (ต้องเป็นของเวอร์ชัน `0.1.0` ไม่ใช่ `0.5.0`!) และ `SHA256SUMS.txt`
4. กดแก้ไข Release → คัดลอกเนื้อหาจาก `docs/RELEASE_NOTES_v0.1.0.md` ไปวาง → ติ๊ก **Set as the latest release** → กด **Publish release** (หรือ **Update release** หากเคยเผยแพร่ไปแล้ว)

## 4. หลังปล่อยเสร็จแล้วควรทำอะไรต่อ
- ลองดาวน์โหลดไฟล์ติดตั้งจากหน้า Releases ของจริงมาติดตั้งบนเครื่องสะอาด (หรืออย่างน้อยตรวจ SHA-256) และเปิดดูเมนู **About** ว่าขึ้น `v0.1.0` และกดลิงก์ไปที่ `github.com/phatysddev/nexus` ถูกต้อง
- หากมีผู้ใช้แจ้งบั๊ก ให้ชวนเปิดที่แท็บ **Issues** (จะใช้เทมเพลตที่เราเตรียมไว้ให้โดยอัตโนมัติ)
- หากมีคนแจ้งช่องโหว่ความปลอดภัย ให้ใช้แท็บ **Security → Advisories** ตามที่ระบุใน `SECURITY.md`
