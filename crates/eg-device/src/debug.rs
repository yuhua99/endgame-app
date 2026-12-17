//! Runtime parameters worth changing while tracking down unsteady tracking, each with the
//! reason. A subset of `rtcfg`; a key the firmware lacks is left out.

use eg_shell::Shell;

use crate::rtcfg::{self, Param};
use crate::Result;

/// Key and why it matters, in display order.
const PARAMS: &[(&str, &str)] = &[
    (
        "pmw3610/smart",
        "Sensor smart mode for dark surfaces, switched on above shutter 45. Turn it off to see whether it lowers the sample rate on a dark ball.",
    ),
    (
        "p2sm/report_ms",
        "How often the mixer sends motion, in ms. The acceleration curve sees the size of each report, so this also changes how acceleration feels.",
    ),
    ("p2sm/twist_global_en", "Twist scroll. Turn it off to rule out false twists."),
    (
        "p2sm/twist_r",
        "How many times, in tenths, the twist must exceed the straight motion over the last 4 reports. Raise it if sensor noise stalls the pointer.",
    ),
    ("p2sm/twist_k", "Straight motion over the last 4 reports above which nothing counts as a twist."),
    (
        "p2sm/twist_exit_ms",
        "How long a twist lasts after it was last seen, in ms. The pointer does not move meanwhile.",
    ),
    (
        "p2sm/balance_tau_ms",
        "Boosts the sensor that reads less, averaged over this many ms. 0 turns it off, to compare on a dark ball.",
    ),
];

pub async fn read(shell: &Shell) -> Result<Vec<Param>> {
    Ok(pick(rtcfg::list(shell).await?))
}

/// `rtcfg::apply`, keeping only `PARAMS`.
pub async fn apply(shell: &Shell, saved: &[Param], new: &[Param]) -> Result<Vec<Param>> {
    Ok(pick(rtcfg::apply(shell, saved, new).await?))
}

/// `rtcfg::reset`, keeping only `PARAMS`.
pub async fn reset(shell: &Shell, key: &str) -> Result<Vec<Param>> {
    Ok(pick(rtcfg::reset(shell, key).await?))
}

pub fn why(key: &str) -> Option<&'static str> {
    PARAMS.iter().find(|(k, _)| *k == key).map(|(_, why)| *why)
}

/// The `PARAMS` found in `all`, in `PARAMS` order.
fn pick(all: Vec<Param>) -> Vec<Param> {
    PARAMS.iter().filter_map(|(key, _)| all.iter().find(|p| p.key == *key).cloned()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn param(key: &str) -> Param {
        Param { key: key.into(), value: 0, default: 0, min: 0, max: 1 }
    }

    #[test]
    fn picks_params_in_order() {
        let all = PARAMS.iter().rev().map(|(k, _)| param(k)).chain([param("ac/history_ttl")]).collect();
        let keys: Vec<String> = pick(all).into_iter().map(|p| p.key).collect();
        assert_eq!(keys, PARAMS.iter().map(|(k, _)| k.to_string()).collect::<Vec<_>>());
    }

    #[test]
    fn missing_keys_are_left_out() {
        let all = vec![param("p2sm/twist_r"), param("p2sm/ema_alpha")];
        assert_eq!(pick(all), [param("p2sm/twist_r")]);
    }
}
