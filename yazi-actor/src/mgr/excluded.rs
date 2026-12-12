use anyhow::Result;
use yazi_core::Ctx;
use yazi_macro::succ;
use yazi_parser::mgr::ExcludedForm;
use yazi_shared::data::Data;

use crate::{Actor, act, mgr::Checkpoint};

pub struct Excluded;

impl Actor for Excluded {
	type Form = ExcludedForm;

	const NAME: &str = "excluded";

	fn act(cx: &mut Ctx, form: Self::Form) -> Result<Data> {
		let pref = &mut cx.tab_mut().pref;
		pref.show_excluded = form.state.bool(pref.show_excluded);

		if cx.level == 1 {
			act!(mgr:sync, Checkpoint::new(cx))?;
		}

		succ!()
	}
}
