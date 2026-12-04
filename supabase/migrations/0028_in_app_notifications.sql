-- 0028: persist in-app notices for order creation/status changes and let users
-- acknowledge them without granting client-side notification writes.

create table public.notification_reads (
  notification_id uuid not null references public.notifications (id) on delete cascade,
  user_id uuid not null references public.profiles (id) on delete cascade,
  read_at timestamptz not null default now(),
  primary key (notification_id, user_id)
);

alter table public.notification_reads enable row level security;
revoke all on public.notification_reads from anon, authenticated;
grant select on public.notification_reads to authenticated;

create policy notification_reads_self on public.notification_reads
  for select to authenticated
  using (user_id = public.current_user_id());

create or replace function public.notify_order_change()
returns trigger
language plpgsql
security definer
set search_path = pg_catalog, public
as $$
begin
  if tg_op = 'UPDATE' and new.status is not distinct from old.status then
    return new;
  end if;

  insert into public.notifications (
    business_id,
    order_id,
    channel,
    template_key,
    title,
    body,
    status,
    sent_at
  ) values (
    new.business_id,
    new.id,
    'in_app',
    case when tg_op = 'INSERT' then 'order_created' else 'order_status_changed' end,
    case when tg_op = 'INSERT' then 'Shipment created' else 'Shipment status updated' end,
    format(
      'Shipment %s is %s.',
      new.reference,
      replace(new.status::text, '_', ' ')
    ),
    'delivered',
    now()
  );

  return new;
end;
$$;

revoke all on function public.notify_order_change() from public, anon, authenticated;

create trigger orders_notify_in_app
  after insert or update of status on public.orders
  for each row execute function public.notify_order_change();

create or replace function public.mark_notification_read(p_notification_id uuid)
returns boolean
language plpgsql
security definer
set search_path = pg_catalog, public
as $$
declare
  v_business_id uuid;
  v_recipient_user_id uuid;
  v_actor uuid := public.current_user_id();
begin
  if v_actor is null then
    raise exception 'authentication required' using errcode = '42501';
  end if;

  select business_id, recipient_user_id
    into v_business_id, v_recipient_user_id
    from public.notifications
   where id = p_notification_id;

  if not found then
    raise exception 'notification not found' using errcode = 'P0002';
  end if;

  if v_recipient_user_id is distinct from v_actor
     and not public.can_operate(v_business_id) then
    raise exception 'not permitted to read this notification'
      using errcode = '42501';
  end if;

  insert into public.notification_reads (notification_id, user_id)
  values (p_notification_id, v_actor)
  on conflict (notification_id, user_id) do nothing;

  return true;
end;
$$;

revoke all on function public.mark_notification_read(uuid) from public, anon;
grant execute on function public.mark_notification_read(uuid) to authenticated;
