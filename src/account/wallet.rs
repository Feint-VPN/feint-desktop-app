//! Invoice data is scoped to the signed-in session. Only Feint can confirm payment.
mod browser;
use super::api::{Change, EXPIRED, Session};
use crate::{
    app::{Activity, App, Sheet},
    profiles::feed::Result,
    ui::{prelude::*, sheet::copy},
};
use reqwest::Method;
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

const INVOICES: &str = "/me/wallet/invoices";
const INVALID: &str = "wallet.invalid";
const PAYMENT_URL: &str = "https://yoomoney.ru/quickpay/confirm";

#[derive(Deserialize)]
struct Invoice {
    id: String,
    status: String,
    source_amount: f64,
}
#[derive(Deserialize)]
struct Payment {
    action: String,
    receiver: String,
    #[serde(rename = "quickpay-form")]
    kind: String,
    #[serde(rename = "paymentType")]
    method: String,
    sum: f64,
    label: String,
}
#[derive(Deserialize)]
struct Created {
    invoice: Invoice,
    payment_form: Payment,
}

#[derive(Clone, PartialEq)]
pub(super) struct Checkout {
    id: Uuid,
    receiver: String,
    cents: u64,
    method: &'static str,
}

fn amount(input: &str) -> Result<u64> {
    let s = input.trim();
    let (whole, frac) = s.split_once([',', '.']).unwrap_or((s, ""));
    let bad = "wallet.amount_error";
    if whole.is_empty()
        || frac.len() > 2
        || !whole
            .bytes()
            .chain(frac.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return Err(bad);
    }
    let cents = format!("{whole}{frac:0<2}")
        .parse::<u64>()
        .map_err(|_| bad)?;
    if cents == 0 || cents > 9_007_199_254_740_991 {
        return Err(bad);
    }
    Ok(cents)
}
fn rubles(cents: u64) -> String {
    format!("{}.{:02}", cents / 100, cents % 100)
}
impl Created {
    fn validate(self, cents: u64, method: &'static str) -> Result<Checkout> {
        let form = self.payment_form;
        let id = Uuid::parse_str(&self.invoice.id).map_err(|_| INVALID)?;
        let expected = cents as f64 / 100.;
        if self.invoice.status != "pending"
            || form.label != id.to_string()
            || form.action != PAYMENT_URL
            || form.kind != "button"
            || form.method != method
            || !matches!(method, "AC" | "PC")
            || !(1..=32).contains(&form.receiver.len())
            || !form.receiver.bytes().all(|b| b.is_ascii_digit())
            || (form.sum - expected).abs() > 1e-6
            || (self.invoice.source_amount - expected).abs() > 1e-6
        {
            return Err(INVALID);
        }
        Ok(Checkout {
            id,
            receiver: form.receiver,
            cents,
            method,
        })
    }
}
impl Session {
    pub(super) async fn create_checkout(
        &self,
        cents: u64,
        method: &'static str,
    ) -> Result<Checkout> {
        let data = self
            .request(
                Method::POST,
                INVOICES,
                Some(json!({"amount":cents as f64/100.,"method":method})),
            )
            .await?;
        let created: Created = serde_json::from_str(&data).map_err(|_| INVALID)?;
        created.validate(cents, method)
    }
    pub(super) async fn check_checkout(&self, checkout: &Checkout) -> Result<String> {
        let id = checkout.id;
        let invoice: Invoice = self.read(&format!("{INVOICES}/{id}")).await?;
        if invoice.id != id.to_string()
            || (invoice.source_amount - checkout.cents as f64 / 100.).abs() > 1e-6
        {
            return Err(INVALID);
        }
        Ok(invoice.status)
    }
}

#[derive(Clone)]
struct Wallet {
    app: App,
    session: Session,
    current: Signal<Option<Checkout>>,
    input: Signal<String>,
    method: Signal<usize>,
}
impl Wallet {
    fn remember(&self, value: Option<Checkout>) {
        *self.session.checkout.lock().unwrap() = value.clone();
        self.current.set(value);
    }
    fn ready(&self) -> bool {
        self.app.sheet.get() == Some(Sheet::Wallet) && self.app.loading.get().is_none()
    }
    fn error(&self, key: &'static str) {
        if key == EXPIRED {
            self.app.logout();
        }
        self.app.note.set(key.into());
    }
    fn create(&self) {
        if !self.ready() || self.current.get().is_some() {
            return;
        }
        let cents = match amount(&self.input.get()) {
            Ok(n) => n,
            Err(e) => return self.error(e),
        };
        let session = self.session.clone();
        let method = if self.method.get() == 0 { "AC" } else { "PC" };
        let wallet = self.clone();
        self.app.transfer_task(
            Activity::Account,
            async move { session.create_checkout(cents, method).await },
            move |_, result| match result {
                Err(e) => wallet.error(e),
                Ok(checkout) => wallet.remember(Some(checkout)),
            },
        );
    }
    fn check(&self, id: Uuid, reopen: bool) {
        if !self.ready() {
            return;
        }
        let Some(checkout) = self.current.get().filter(|c| c.id == id) else {
            return;
        };
        let wallet = self.clone();
        let session = self.session.clone();
        self.app.transfer_task(
            Activity::Account,
            {
                let expected = checkout.clone();
                async move { session.check_checkout(&expected).await }
            },
            move |app, result| {
                let status = match result {
                    Err(e) => return wallet.error(e),
                    Ok(status) => status,
                };
                match status.as_str() {
                    "paid" => {
                        wallet.remember(None);
                        app.sheet.set(None);
                        app.account_change(Change::Read);
                        app.note.set("wallet.paid".into());
                    }
                    "expired" | "cancelled" => {
                        wallet.remember(None);
                        app.note.set("wallet.closed".into());
                    }
                    "pending" if reopen => {
                        if browser::open(&checkout).is_err() {
                            wallet.error("wallet.browser_error");
                        }
                    }
                    "pending" | "processing" => {
                        app.note.set("wallet.pending".into());
                    }
                    _ => wallet.error(INVALID),
                };
            },
        );
    }
    fn content(&self, pending: Option<Checkout>) -> View {
        let mut view = column().w_full().px(18.).items_center().gap(10.).child(
            row()
                .h(38.)
                .items_center()
                .child(title("wallet.title", 18.)),
        );
        if let Some(c) = pending {
            let next = self.clone();
            let open = self.clone();
            let id = c.id;
            let name = if c.method == "AC" {
                "wallet.card"
            } else {
                "wallet.money"
            };
            return view
                .child(raw_text(format!("{} ₽", rubles(c.cents)), 28., INK).font_weight(600))
                .child(caption(name, 14., DIM))
                .child(copy(
                    &crate::i18n::t("wallet.recipient").replace("{number}", &c.receiver),
                ))
                .child(copy("wallet.confirm_hint"))
                .child(
                    action("wallet.open", "external", false)
                        .w_full()
                        .on_click(move || open.check(id, true)),
                )
                .child(
                    action("wallet.change", "pencil", false)
                        .w_full()
                        .on_click(move || {
                            if next.ready()
                                && next
                                    .current
                                    .with(|v| v.as_ref().is_some_and(|c| c.id == id))
                            {
                                next.remember(None);
                            }
                        }),
                );
        }
        let m = self.method.clone();
        let set = m.clone();
        let mut presets = row().w_full().gap(6.);
        for n in [100, 300, 500] {
            let input = self.input.clone();
            presets = presets.child(
                action(&format!("{n} ₽"), "", false)
                    .w(0.)
                    .grow()
                    .h(36.)
                    .on_click(move || {
                        input.set(n.to_string());
                    }),
            );
        }
        view = view
            .child(super::tabs(
                vec!["wallet.card", "wallet.money"],
                move || m.get(),
                move |i| {
                    set.set(i);
                },
            ))
            .child(input("wallet.amount", "wallet.amount", self.input.clone(), false).w_full())
            .child(presets)
            .child(copy("wallet.hint"));
        view
    }
}
pub(crate) fn form(a: &App, cx: &mut Context) -> (View, View) {
    let Some(session) = a.member.borrow().as_ref().map(|m| m.session.clone()) else {
        return (div(), div());
    };
    let prior = session.checkout.lock().unwrap().clone();
    let entered = prior.as_ref().map(|c| rubles(c.cents)).unwrap_or_default();
    let method = usize::from(prior.as_ref().is_some_and(|c| c.method == "PC"));
    let current = cx.state(prior);
    let form = Wallet {
        app: a.clone(),
        session,
        current: current.clone(),
        input: cx.state(entered),
        method: cx.state(method),
    };
    let fields = form.clone();
    let watch = current.clone();
    let busy = a.loading.clone();
    (
        morph(move || watch.get(), move |c, _| fields.content(c))
            .pointer_events_when(move || busy.get().is_none()),
        morph(
            move || current.get(),
            move |c, _| {
                let form = form.clone();
                let id = c.map(|v| v.id);
                action(
                    if id.is_some() {
                        "wallet.check"
                    } else {
                        "wallet.create"
                    },
                    "",
                    true,
                )
                .h(46.)
                .w_full()
                .on_click(move || {
                    if let Some(id) = id {
                        form.check(id, false)
                    } else {
                        form.create()
                    }
                })
            },
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn amounts_and_checkout_must_match() {
        assert_eq!(amount(" 50,1 "), Ok(5010));
        assert_eq!(amount("0.05"), Ok(5));
        assert_eq!(rubles(5010), "50.10");
        for bad in ["", "0", "1.021", "-1", "1e2", "1.2.3", "NaN"] {
            assert!(amount(bad).is_err());
        }
        let id = Uuid::new_v4().to_string();
        let data = json!({"invoice":{"id":id,"status":"pending","source_amount":50.10},
            "payment_form":{"action":PAYMENT_URL,"label":id,"receiver":"123456789","quickpay-form":"button","paymentType":"PC","sum":50.10}});
        let valid = |data: serde_json::Value| {
            serde_json::from_value::<Created>(data)
                .unwrap()
                .validate(5010, "PC")
                .is_ok()
        };
        assert!(valid(data.clone()));
        for (field, wrong) in [
            ("action", json!("https://example.invalid/")),
            ("receiver", json!("not numeric")),
            ("label", json!("other")),
            ("paymentType", json!("AC")),
            ("sum", json!(60)),
        ] {
            let mut altered = data.clone();
            altered["payment_form"][field] = wrong;
            assert!(!valid(altered));
        }
    }
}
