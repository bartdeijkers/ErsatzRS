//! ADR 0150. Derive independent host pages from a verified artifact.
use super::{
    teletext_work, GuideRefreshNativeError as Error, GuideRefreshReloadContext,
    NativeGuideRuntimeOutput, TeletextGuideRefreshStatus,
};
use crate::host::{
    teletext_authoring::static_recipe,
    teletext_channel_documents::{
        encode_original_producer_documents, TeletextChannelDocumentEncodingPolicy,
    },
};
use ersatzrs_app::teletext_profile_documents::TeletextProfileDocument;
use ersatzrs_domain::{TeletextCustomPagesDocument, TeletextCustomPagesWire};
use ersatzrs_ffmpeg::teletext::{EncodedTeletextAuthoredService, TeletextEncodingRegion};
use std::{collections::BTreeSet, sync::Arc, time::Instant};

impl NativeGuideRuntimeOutput {
    /// The full service has already passed its manual or runtime fingerprint.
    /// No new lookup of element assignments, templates or programme values.
    pub(crate) async fn independent_pages(
        &self,
        context: GuideRefreshReloadContext<'_>,
    ) -> Result<Option<Self>, Error> {
        let Some(wire) = static_recipe(&self.seed, &context).await? else {
            return Ok(None);
        };
        let root = self.service.clone();
        let service = teletext_work::spawn_blocking(context.hold, move || {
            compile(wire, &root, context.encoding, context.deadline)
        })
        .await
        .map_err(|_| Error::WorkerFailed)??;
        Ok(service.map(|service| Self {
            seed: self.seed.clone(),
            origin: self.origin.clone(),
            selection: self.selection.clone(),
            service: Arc::new(service),
            deadline: context.deadline,
            status: TeletextGuideRefreshStatus::Unavailable,
            available_until: self.available_until,
        }))
    }
}

/// Keep complete static rotations. Navigation is optional and cannot give
/// a missing producer veto power over the host pages pointing to it.
fn independent(wire: &mut TeletextCustomPagesWire) {
    let dynamic: BTreeSet<_> = wire
        .pages
        .iter()
        .filter(|page| !page.dynamic_fields.is_empty())
        .map(|page| page.page)
        .collect();
    wire.pages.retain(|page| !dynamic.contains(&page.page));
    let present: BTreeSet<_> = wire.pages.iter().map(|p| (p.page, p.subcode)).collect();
    for page in &mut wire.pages {
        page.channel_links.retain(|link| {
            let target = link.target.page.get();
            match link.target.subcode {
                Some(code) => present.contains(&(target, code.get())),
                None => present
                    .range((target, 0)..=(target, u16::MAX))
                    .next()
                    .is_some(),
            }
        });
    }
}

fn compile(
    mut wire: TeletextCustomPagesWire,
    root: &EncodedTeletextAuthoredService,
    mut policy: TeletextChannelDocumentEncodingPolicy,
    deadline: Instant,
) -> Result<Option<EncodedTeletextAuthoredService>, Error> {
    Error::check_deadline(deadline)?;
    independent(&mut wire);
    if wire.pages.is_empty() {
        return Ok(None);
    }
    let generation = wire.generation.clone();
    let mut document = TeletextCustomPagesDocument::from_wire(wire, &generation)
        .map_err(|_| Error::NeedsReview)?;
    let initial = root.declared().semantic().base().initial_page;
    let entry = document
        .draft()
        .pages
        .iter()
        .map(|p| p.address)
        .min_by_key(|a| (a.page != initial, a.page.get() != 100, a.page, a.subcode))
        .ok_or(Error::NeedsReview)?;
    document
        .select_initial_page(entry.page)
        .map_err(|_| Error::NeedsReview)?;
    policy.entry = Some(entry);
    policy.transmissions.clear();
    let service = encode_original_producer_documents(
        Some(0),
        vec![TeletextProfileDocument::CustomPages(Box::new(document))],
        Vec::new(),
        deadline,
        Some(TeletextEncodingRegion::WesternLatin),
        policy,
    )?
    .encoded
    .ok_or(Error::NeedsReview)?
    .with_resource_lifecycle_variants(deadline)?;
    // Reject any unrepresented editorial effect, retargeted navigation, magazine
    // dependency or resource rather than silently publishing different packets.
    if service.magazine_units() != root.magazine_units()
        || !service.pages().iter().all(|page| {
            page.resource_header().is_none()
                && root
                    .pages()
                    .iter()
                    .any(|original| page.matches_with_links_removed(original))
        })
    {
        return Err(Error::NeedsReview);
    }
    Error::check_deadline(deadline)?;
    Ok(Some(service))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ersatzrs_domain::{
        TeletextCustomPageWire, TeletextElementBinding, TeletextElementBindingSource,
        TeletextNavigationLink, TeletextNavigationRole, TeletextNavigationTarget,
        TeletextPageNumber, TELETEXT_CUSTOM_PAGES_SCHEMA,
    };

    #[test]
    fn outage_keeps_static_pages_and_suppresses_only_unavailable_targets() {
        let page = |page, subcode, target: Option<u16>| TeletextCustomPageWire {
            element_id: 1,
            element_revision: 1,
            page,
            subcode,
            national_option: 0,
            cycle_seconds: None,
            rows: Vec::new(),
            dynamic_fields: Vec::new(),
            channel_links: target
                .into_iter()
                .map(|number| TeletextNavigationLink {
                    role: TeletextNavigationRole::Red,
                    target: TeletextNavigationTarget {
                        page: TeletextPageNumber::new(number).unwrap(),
                        subcode: None,
                    },
                })
                .collect(),
        };
        let mut dynamic = page(102, 1, None);
        dynamic.dynamic_fields.push(TeletextElementBinding {
            field: "NOW".into(),
            subpage: 0,
            row: 1,
            column: 1,
            length: 10,
            source: TeletextElementBindingSource::NowTitle,
            static_text: String::new(),
        });
        let mut wire = TeletextCustomPagesWire {
            generation: "test".into(),
            schema: TELETEXT_CUSTOM_PAGES_SCHEMA.into(),
            pages: vec![
                page(100, 0, Some(101)),
                page(101, 0, Some(100)),
                page(102, 0, None),
                dynamic,
                page(103, 0, Some(102)),
                page(104, 0, Some(105)),
                page(105, 0, Some(200)),
            ],
        };
        let mut exact = page(106, 0, Some(101));
        exact.channel_links[0].target.subcode =
            Some(ersatzrs_domain::TeletextSubcode::new(1).unwrap());
        wire.pages.push(exact);
        let mut expected = wire.pages.clone();
        expected.retain(|p| p.page != 102);
        for p in &mut expected {
            if matches!(p.page, 103 | 105 | 106) {
                p.channel_links.clear();
            }
        }
        independent(&mut wire);
        assert_eq!(wire.pages, expected);
        independent(&mut wire);
        assert_eq!(wire.pages, expected);
    }
}
