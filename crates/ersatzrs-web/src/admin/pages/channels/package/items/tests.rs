use super::*;

fn sample() -> Report {
    Report {
        channel_id: 7,
        name: "Local".into(),
        package_id: "demo.news".into(),
        revision: 23,
        has_lineup: true,
        has_retained: false,
        retained: false,
        state: State::Ready,
        failure: None,
        available: 2,
        unavailable: 3,
        unknown: 68,
        filter: Some(Availability::Unknown),
        page: 2,
        pages: 3,
        items: vec![Programme {
            position: 29,
            item_id: "morning".into(),
            title: Some("<script>bad()</script>".into()),
            availability: Availability::Unknown,
            problem: Some(Problem::NoProvider),
            retryable: true,
        }],
    }
}

#[test]
fn channel_package_items_keep_feed_positions_and_pagination_when_filtered() {
    Owner::new().with(|| {
        let html = panel(sample(), false).to_html();
        for group in ["all", "available", "unavailable", "unknown"] {
            assert!(html.contains(&format!("package=items-7-{group}-1#channel-package")));
        }
        assert_eq!(html.matches("aria-current=\"page\"").count(), 1);
        assert!(html.contains("package=items-7-unknown-2#channel-package"));
        assert!(html.contains("package=items-7-unknown-3#channel-package"));
        assert!(html.contains("data-availability=\"unknown\""));
        assert!(html.contains(tr(TextKey::ChannelPackageNoProvider)));
        assert!(!html.contains("<script>"));
        assert!(html.contains("morning"));
        assert!(html.contains("name=\"channel_id\" value=\"7\""));
        assert!(html.contains("name=\"revision\" value=\"23\""));
        assert!(html.contains("name=\"position\" value=\"29\""));
        assert!(html.contains("name=\"action\" value=\"retry\""));
    });
}

#[test]
fn channel_package_items_distinguish_queued_work_from_failed_replacement() {
    Owner::new().with(|| {
        let mut report = sample();
        report.state = State::Pending;
        report.items[0].retryable = false;
        let pending = panel(report.clone(), true).to_html();
        assert!(pending.contains(tr(TextKey::ChannelPackageRetried)));
        assert!(pending.contains(tr(TextKey::ChannelProgrammingPending)));
        assert!(!pending.contains("package-retry"));

        report.state = State::Failed;
        report.failure = Some(Problem::Feed);
        report.items.clear();
        report.page = 1;
        report.pages = 1;
        let failed = panel(report, false).to_html();
        assert!(failed.contains(tr(TextKey::ChannelProgrammingFeed)));
        assert!(failed.contains(tr(TextKey::ChannelPackageRetained)));
        assert!(failed.contains(tr(TextKey::NoItemsToDisplay)));
        assert!(!failed.contains("package-retry"));
        assert!(!failed.contains("rel=\"next\""));
    });
}

#[test]
fn channel_package_items_switch_retained_report_without_mixing_filters_or_retries() {
    Owner::new().with(|| {
        let mut report = sample();
        report.state = State::Failed;
        report.has_retained = true;
        report.items[0].retryable = false;
        let failed = panel(report.clone(), false).to_html();
        assert!(failed.contains("package=retained-7-all-1#channel-package"));
        assert!(!failed.contains("package-retry"));

        report.retained = true;
        report.items[0].retryable = true;
        let retained = panel(report, false).to_html();
        assert!(retained.contains(tr(TextKey::ChannelPackageActiveBundle)));
        assert!(retained.contains("package=items-7-all-1#channel-package"));
        assert!(retained.contains("package=retained-7-unknown-2#channel-package"));
        assert!(retained.contains("package=retained-7-unknown-3#channel-package"));
        assert!(retained.contains("package=retained-7-unavailable-1#channel-package"));
        assert!(retained.contains("package-retry"));
    });
}
