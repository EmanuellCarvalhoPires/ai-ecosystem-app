//! Formatação de carimbos de data/hora para notas e arquivos de log.

use chrono::{DateTime, Datelike, FixedOffset, Local, Timelike, Utc};

/// Devolve as partes de data e hora (dia, mês, ano, hora, minuto)
/// considerando o deslocamento em minutos informado ou o fuso local da máquina.
fn partes_data_hora(t: DateTime<Utc>, deslocamento_min: Option<i32>) -> (u32, u32, i32, u32, u32) {
    match deslocamento_min {
        Some(minutos) => {
            let offset = FixedOffset::east_opt(minutos * 60)
                .unwrap_or_else(|| FixedOffset::east_opt(0).unwrap());
            let dt = t.with_timezone(&offset);
            (dt.day(), dt.month(), dt.year(), dt.hour(), dt.minute())
        }
        None => {
            let dt = t.with_timezone(&Local);
            (dt.day(), dt.month(), dt.year(), dt.hour(), dt.minute())
        }
    }
}

/// Carimbo de entrada de log no formato `"dd/MM/yyyy - HH:mm"`.
pub fn carimbo_entrada(t: DateTime<Utc>, deslocamento_min: Option<i32>) -> String {
    let (d, m, y, h, min) = partes_data_hora(t, deslocamento_min);
    format!("{d:02}/{m:02}/{y:04} - {h:02}:{min:02}")
}

/// Carimbo para nome de arquivo no formato `"dd-MM-yyyy - HHhmm"`.
pub fn carimbo_arquivo(t: DateTime<Utc>, deslocamento_min: Option<i32>) -> String {
    let (d, m, y, h, min) = partes_data_hora(t, deslocamento_min);
    format!("{d:02}-{m:02}-{y:04} - {h:02}h{min:02}")
}

/// Carimbo para decisões e fatos da sessão no formato `"dd/MM/yyyy HH:mm"`.
pub fn carimbo_fatos(t: DateTime<Utc>, deslocamento_min: Option<i32>) -> String {
    let (d, m, y, h, min) = partes_data_hora(t, deslocamento_min);
    format!("{d:02}/{m:02}/{y:04} {h:02}:{min:02}")
}

#[cfg(test)]
mod testes {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn testa_carimbos_com_fuso_fixo() {
        let t = Utc.with_ymd_and_hms(2026, 10, 21, 15, 4, 30).unwrap();
        // Deslocamento -180 minutos (UTC-3)
        assert_eq!(carimbo_entrada(t, Some(-180)), "21/10/2026 - 12:04");
        assert_eq!(carimbo_arquivo(t, Some(-180)), "21-10-2026 - 12h04");
        assert_eq!(carimbo_fatos(t, Some(-180)), "21/10/2026 12:04");

        // UTC
        assert_eq!(carimbo_entrada(t, Some(0)), "21/10/2026 - 15:04");
        assert_eq!(carimbo_arquivo(t, Some(0)), "21-10-2026 - 15h04");
    }
}
