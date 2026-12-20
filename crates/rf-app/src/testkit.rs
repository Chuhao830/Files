//! Test-only i18n helper shared by the retained views' tests: wait until the interface settles on Turkish before running an
//! assertion about translated labels.

/// Run `body` once the i18n has settled on Turkish; panics if it does not settle in time.
pub(crate) fn while_turkish(body: impl Fn()) {
    for _ in 0..400 {
        if crate::i18n::is_tr() {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(&body));
            if crate::i18n::is_tr() {
                if let Err(e) = result {
                    std::panic::resume_unwind(e);
                }
                return;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the interface language did not settle on Turkish");
}
