-- Run in the owner's SQL editor. No public reporting endpoint is exposed.
select day,
  count(*) filter (where event='app_activation' and activation_kind='new') as new_installations,
  count(*) filter (where event='app_activation' and activation_kind='existing') as existing_installations_first_seen,
  count(*) filter (where event='app_launch') as app_launches,
  count(distinct installation) filter (where event='app_launch') as daily_active_installations,
  count(*) filter (where event='page_view') as page_views,
  count(distinct installation) filter (where event='page_view') as daily_website_browsers,
  count(*) filter (where event='download_click') as download_clicks
from analytics.events
where not is_test
group by day order by day desc;
