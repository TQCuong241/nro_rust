//! Public event bulletin, separate from the game schedule and admin credentials.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct Bulletin {
    title: String,
    summary: String,
    body: String,
    published: bool,
}

impl Default for Bulletin {
    fn default() -> Self {
        Self {
            title: "Noel 2026 • Săn boss, gọi Rồng Băng".into(),
            summary: "Sưu tập đủ 7 Trụ Cột để mở Vòng Băng Tuyết và chọn 1 cải trang vĩnh viễn. Săn Tuần Lộc, thu thập Ngọc Rồng Băng và gọi rồng nhận điều ước.".into(),
            body: "Săn boss Noel
10 Tuần Lộc xuất hiện ngẫu nhiên ở các khu của Làng Aru, Làng Mori, Làng Kakarot và ba vách núi gần làng. Sau khi bị hạ, mỗi con hồi sinh ở vị trí mới sau 60 giây.
Hạ boss ở giai đoạn cuối có 20% cơ hội nhận 1 Capsule Ngọc Rồng Băng. Mở capsule để lấy đủ 7 viên. Mỗi 3 nhiệm vụ siêu khó của Bò Mộng cũng tặng 1 capsule.

Quà từ ba boss
Tuần Lộc, Gôku Santa và Chi Chi Tuần Lộc có hai lượt rơi riêng cho Túi Quà Noel và Thiệp Giáng Sinh, mỗi lượt 50%. Mang Túi Đựng Quà của Santa khi săn Tuần Lộc hoặc Gôku Santa để đổi 1 túi lấy 1–3 thỏi vàng. Chi Chi Tuần Lộc có thêm 50% cơ hội rơi 5 kẹo.

Bảy cải trang Trụ Cột
Hộp Kẹo Đặc Biệt (gói từ 99 Kẹo tại Bà Hạt Mít) đổi được +10 điểm Hộp Kẹo và 1 Hộp Quà Giáng Sinh: mở chắc chắn nhận 10 Thỏi Vàng kèm tỷ lệ cao 50% ra 1 trong 7 cải trang Trụ Cột! Hòm Noel 2026 ở Chi Chi / Quy Lão có 10% ra Trụ Cột. Mỗi bộ tăng 30% sức đánh, 30% HP, 30% KI và có 5 dòng ngẫu nhiên (20% vĩnh viễn, 80% có hạn 7–30 ngày).

Sưu tập 7 Trụ Cột & Xưởng Tinh Hoa
Từ bản cập nhật này, mỗi lần mở Hộp Quà Giáng Sinh hoặc Hòm Noel 2026 trúng một Trụ Cột mới, nhân vật được ghi nhận thêm 1 bộ (cả bản có hạn và vĩnh viễn đều tính, không mất tiến độ khi hết hạn).
• Nội tại Bộ Sưu Tập vĩnh viễn (có tác dụng kể cả khi không mặc cải trang Noel): 3/7 bộ +3% HP/KI/SĐ, 5/7 bộ +6% HP/KI/SĐ, 7/7 bộ +10% HP/KI/SĐ, +5% Sát thương chí mạng và mở Vòng Băng Tuyết dưới chân.
• Quà đủ 7/7 bộ: gặp Bà Hạt Mít → Sưu tập Trụ Cột để chọn 1 Trụ Cột VIP vĩnh viễn (35–40% SĐ/HP/KI và 5 dòng cao cấp không ra dòng thấp, chỉ nhận 1 lần/nhân vật).
• Tinh Hoa Trụ Cột (mở trùng bộ đã có tự cộng +1): vào Bà Hạt Mít → Sưu tập Trụ Cột → Nâng cấp & Tẩy dòng khi đang mặc Trụ Cột vĩnh viễn để Tẩy 5 dòng VIP (2 Tinh Hoa) hoặc Nâng cấp +1% SĐ/HP/KI (3 Tinh Hoa, tối đa Cấp 5 = +5% thêm).

Sao Pha Lê 8 sao
Đập và ép tối đa 8 sao, kể cả trong Noel. Các mốc 1, 2, 3, 5 và 7 món chỉ tính khi ép đủ 8 sao trong sự kiện. Nhận quà tại Bà Hạt Mít trong mục Ước Noel, chọn Quà 8 sao & Top.

Đua top
Gói 99 kẹo, 1 Gói Quà và 3 Dây Kim Tuyến tại Bà Hạt Mít. Đổi mỗi Hộp Kẹo Đặc Biệt nhận ngay +10 điểm Hộp Kẹo và 1 Hộp Quà Giáng Sinh (mở ra 10 Thỏi Vàng + 50% Trụ Cột). Mở Túi Quà Noel hoặc gửi Thiệp tại Chi Chi để tăng điểm hai bảng còn lại. Gặp Chi Chi ở Đảo Kamê để xem thứ hạng.".into(),
            published: true,
        }
    }
}

pub fn read(dir: &Path, admin: bool) -> Result<String, &'static str> {
    let bulletin: Bulletin = match fs::read(dir.join("event-news.json")) {
        Ok(bytes) => {
            serde_json::from_slice(&bytes).map_err(|_| "Dữ liệu thông báo không hợp lệ.")?
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Bulletin::default(),
        Err(_) => return Err("Không đọc được thông báo sự kiện."),
    };
    if !admin && !bulletin.published {
        return Ok(json!({"published":false}).to_string());
    }
    let schedule: Value = match fs::read(dir.join("noel-2026.json")) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            json!({"enabled":true,"start_sec":1797426000u64,"end_sec":1798995540u64})
        }
        Err(_) => Value::Null,
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let mut data = json!(bulletin);
    data["schedule"] = json!({
        "enabled":schedule["enabled"].as_bool().unwrap_or(false),
        "start_sec":schedule["start_sec"].as_u64(),
        "end_sec":schedule["end_sec"].as_u64(),
        "now_sec":now,
    });
    Ok(data.to_string())
}

pub fn save(dir: &Path, body: &str) -> Result<String, &'static str> {
    static WRITER: Mutex<()> = Mutex::new(());
    let mut new: Bulletin =
        serde_json::from_str(body).map_err(|_| "Thiếu hoặc sai trường thông báo.")?;
    for (text, limit) in [
        (&mut new.title, 100),
        (&mut new.summary, 350),
        (&mut new.body, 16000),
    ] {
        *text = text.trim().to_string();
        if text.is_empty() || text.chars().count() > limit || text.contains('\0') {
            return Err("Hãy điền đầy đủ tiêu đề, tóm tắt và nội dung trong giới hạn.");
        }
    }
    let _guard = WRITER.lock().map_err(|_| "Không thể khóa thông báo.")?;
    let tmp = dir.join("event-news.json.tmp");
    let bytes = serde_json::to_vec_pretty(&new).map_err(|_| "Không thể tạo thông báo.")?;
    fs::create_dir_all(dir)
        .and_then(|_| fs::write(&tmp, bytes))
        .and_then(|_| fs::rename(&tmp, dir.join("event-news.json")))
        .map_err(|_| "Không thể lưu thông báo sự kiện.")?;
    read(dir, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn event_news_publication_keeps_drafts_private_and_does_not_touch_schedule() {
        let dir = std::env::temp_dir().join(format!(
            "event-news-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let schedule = br#"{"enabled":false,"start_sec":100,"end_sec":200}"#;
        fs::write(dir.join("noel-2026.json"), schedule).unwrap();
        let mut v = json!({"title":"Bản thử","summary":"Thông báo","body":"Nội dung riêng","published":false});
        assert!(
            save(&dir, &v.to_string())
                .unwrap()
                .contains("Nội dung riêng")
        );
        assert_eq!(read(&dir, false).unwrap(), r#"{"published":false}"#);
        v["published"] = json!(true);
        save(&dir, &v.to_string()).unwrap();
        assert!(read(&dir, false).unwrap().contains("Nội dung riêng"));
        v["body"] = json!("");
        assert!(save(&dir, &v.to_string()).is_err());
        assert_eq!(fs::read(dir.join("noel-2026.json")).unwrap(), schedule);
        for file in ["event-news.json", "noel-2026.json"] {
            fs::remove_file(dir.join(file)).unwrap();
        }
        fs::remove_dir(dir).unwrap();
    }
}
