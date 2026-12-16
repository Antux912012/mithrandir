use std::fs;
use super::resolve_sys_path;

#[derive(Debug, Clone)]
pub struct MemoryInfo {
    pub total_gib: f32,
    pub available_gib: f32,
    pub used_gib: f32,
    pub form_factor: String,
    pub speed_recommendation: String,
    pub max_capacity_estimate: String,
    pub pin_count: String,
    pub recommended_search: String,
}

impl MemoryInfo {
    pub fn collect(device_model: &str, cpu_model: &str) -> Self {
        let (total_kb, avail_kb) = parse_meminfo();
        let total_gib = (total_kb as f32) / (1024.0 * 1024.0);
        let available_gib = (avail_kb as f32) / (1024.0 * 1024.0);
        let used_gib = (total_gib - available_gib).max(0.0);

        let (form_factor, speed_recommendation, pin_count, max_capacity_estimate) = deduce_memory_specs(cpu_model);

        let recommended_search = format!("{} RAM upgrade {} SODIMM", device_model, form_factor);

        Self {
            total_gib,
            available_gib,
            used_gib,
            form_factor,
            speed_recommendation,
            max_capacity_estimate,
            pin_count,
            recommended_search,
        }
    }
}

pub fn parse_meminfo() -> (u64, u64) {
    let mut total_kb = 0;
    let mut avail_kb = 0;

    let path = resolve_sys_path("/proc/meminfo");
    if let Ok(content) = fs::read_to_string(path) {
        for line in content.lines() {
            if line.starts_with("MemTotal:") {
                total_kb = parse_kb_line(line);
            } else if line.starts_with("MemAvailable:") {
                avail_kb = parse_kb_line(line);
            }
        }
    }
    (total_kb, avail_kb)
}

fn parse_kb_line(line: &str) -> u64 {
    line.split_whitespace()
        .nth(1)
        .and_then(|val| val.parse().ok())
        .unwrap_or(0)
}

pub fn deduce_memory_specs(cpu_model: &str) -> (String, String, String, String) {
    let lower = cpu_model
        .to_lowercase()
        .replace("(tm)", "")
        .replace("(r)", "");
    let intel_sku: Option<u32> = ["i3-", "i5-", "i7-", "i9-"]
        .iter()
        .find_map(|prefix| {
            lower.split(prefix).nth(1).map(|rest| {
                rest.chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect::<String>()
            })
        })
        .and_then(|digits| digits.parse::<u32>().ok());

    if lower.contains("12th")
        || lower.contains("13th")
        || lower.contains("14th")
        || lower.contains("15th")
        || lower.contains("core ultra")
        || lower.contains("ryzen 7000")
        || lower.contains("ryzen 8000")
        || lower.contains("ryzen 9000")
        || intel_sku.is_some_and(|s| s >= 12000)
    {
        (
            "DDR5".into(),
            "4800 MHz / 5600 MHz".into(),
            "262-pin SO-DIMM (1.1V)".into(),
            "Up to 64 GB (2x 32 GB)".into(),
        )
    } else if intel_sku.is_some_and(|s| (2000..6000).contains(&s)) {
        // Intel 2nd–5th Gen (Sandy Bridge / Ivy Bridge / Haswell 4th Gen / Broadwell)
        (
            "DDR3 / DDR3L".into(),
            "1333 MHz / 1600 MHz".into(),
            "204-pin SO-DIMM (1.35V / 1.5V)".into(),
            "Up to 16 GB / 32 GB (2x 8 GB / 2x 16 GB)".into(),
        )
    } else if intel_sku.is_some()
        || lower.contains("i3-")
        || lower.contains("i5-")
        || lower.contains("i7-")
        || lower.contains("i9-")
        || lower.contains("ryzen")
    {
        (
            "DDR4".into(),
            "2133 MHz / 2400 MHz / 2666 MHz / 3200 MHz".into(),
            "260-pin SO-DIMM (1.2V Non-ECC)".into(),
            "Up to 32 GB (2x 16 GB)".into(),
        )
    } else {
        (
            "DDR4 / LPDDR4".into(),
            "Standard SODIMM".into(),
            "260-pin SO-DIMM".into(),
            "Up to 32 GB".into(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::deduce_memory_specs;

    #[test]
    fn deduces_haswell_ddr3_and_core_ultra_ddr5() {
        let (haswell_type, _, haswell_form, _) =
            deduce_memory_specs("Intel(R) Core(TM) i7-4770HQ CPU @ 2.20GHz");
        assert!(haswell_type.contains("DDR3"));
        assert!(haswell_form.contains("204-pin"));

        let (ultra_type, _, ultra_form, _) =
            deduce_memory_specs("Intel(R) Core(TM) Ultra 7 155H");
        assert_eq!(ultra_type, "DDR5");
        assert!(ultra_form.contains("262-pin"));
    }
}
