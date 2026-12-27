//! What is said about measurements that were pasted or imported.
use crate::i18n;
use pdfcraft_engine::Carried;

pub(crate) fn message(c: &Carried) -> String {
    let count = |n: usize, one: &str, many: &str| (n > 0).then(|| i18n::trn(i18n::current(), n as u64, one, many));
    let rescaled = count(
        c.rescaled.count,
        "{n} pasted measurement now uses this page's scale: {was} became {now}.",
        "{n} pasted measurements now use this page's scale. The first was {was} and is now {now}.",
    );
    let kept = count(
        c.kept,
        "{n} measurement in the file has no scale that can be used, so the one in this document was kept.",
        "{n} measurements in the file have no scale that can be used, so the ones in this document were kept.",
    );
    let unreadable = count(
        c.unreadable,
        "{n} measurement came in without a scale that can be used, so it has no figure.",
        "{n} measurements came in without a scale that can be used, so they have no figures.",
    );
    let rescaled = rescaled.map(|t| t.replace("{was}", &c.rescaled.was).replace("{now}", &c.rescaled.now));
    [rescaled, kept, unreadable].into_iter().flatten().collect::<Vec<_>>().join(" ")
}
