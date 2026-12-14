create schema if not exists analytics;
revoke all on schema analytics from public;
create table if not exists analytics.events (
 source text not null check(source in ('app','web')),
 event text not null check(event in ('app_activation','app_launch','page_view','download_click')),
 event_id text not null check(event_id ~ '^[0-9a-f]{32}$'),
 installation text not null check(installation ~ '^[0-9a-f]{32}$'),
 day date not null default (now() at time zone 'utc')::date,
 version text, activation_kind text, page text,
 is_test boolean not null default false,
 primary key(source,event,event_id)
);
create index if not exists events_installation_day on analytics.events(source,installation,day);
revoke all on analytics.events from public;

-- No per-event records, session or installation keys for desktop counts.
create table if not exists analytics.turn_counts (
 day date not null default (now() at time zone 'utc')::date,
 version text not null,
 mode text not null,
 outcome text not null,
 is_test boolean not null,
 total bigint not null default 1,
 primary key(day,version,mode,outcome,is_test)
);
revoke all on analytics.turn_counts from public;
