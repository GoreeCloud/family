-- Synthetic PostgreSQL contract. Apply only to a disposable empty database.
BEGIN;
SET LOCAL ROLE family_fixture_schema_owner;
CREATE SCHEMA family;
REVOKE CREATE ON SCHEMA public FROM PUBLIC;
REVOKE ALL ON SCHEMA family FROM PUBLIC;
CREATE TABLE family.households(
 id uuid PRIMARY KEY,
 -- Highest trusted server time seen by a protected change. Never moves back.
 observed_at timestamptz NOT NULL DEFAULT '-infinity'
);
-- Database lineage and authority epoch. A restored, copied or promoted database
-- is not the database that last received revocations, so it must not authorize
-- anything until a trusted operator starts a new epoch (family.begin_epoch).
CREATE TABLE family.lineage(
 singleton boolean PRIMARY KEY DEFAULT true CHECK(singleton),
 epoch bigint NOT NULL CHECK(epoch BETWEEN 1 AND 9007199254740991),
 system_identifier bigint NOT NULL,database_oid oid NOT NULL,timeline text NOT NULL,
 started_at timestamptz NOT NULL,
 -- Time of the last heartbeat or epoch start. Older than the witness outside
 -- this database means that the database was set back in place.
 beat_at timestamptz NOT NULL
);
ALTER TABLE family.lineage ENABLE ROW LEVEL SECURITY;
REVOKE ALL ON family.lineage FROM PUBLIC;
-- Cluster identity, database identity and WAL timeline of the running server.
-- A read-only standby cannot report a write timeline and therefore errors.
CREATE FUNCTION family.server_lineage(OUT system_identifier bigint,OUT database_oid oid,OUT timeline text)
LANGUAGE sql STABLE SET search_path=pg_catalog,family AS $$
 SELECT c.system_identifier,(SELECT d.oid FROM pg_database d WHERE d.datname=current_database()),
 left(pg_walfile_name(pg_current_wal_lsn()),8) FROM pg_control_system() c;
$$;
INSERT INTO family.lineage SELECT true,1,l.system_identifier,l.database_oid,l.timeline,t,t FROM family.server_lineage() l,clock_timestamp() t;
CREATE FUNCTION family.current_epoch() RETURNS bigint LANGUAGE sql STABLE SET search_path=pg_catalog,family AS $$
 SELECT epoch FROM family.lineage;
$$;
-- False for every restored or copied database until a new epoch is started.
CREATE FUNCTION family.lineage_current() RETURNS boolean LANGUAGE sql STABLE SET search_path=pg_catalog,family AS $$
 SELECT EXISTS(SELECT 1 FROM family.lineage l,family.server_lineage() s WHERE l.system_identifier=s.system_identifier
 AND l.database_oid=s.database_oid AND l.timeline=s.timeline);
$$;
-- The live clock is compared, not the statement time: a protected change may
-- advance the watermark earlier within the same client message.
CREATE FUNCTION family.clock_sound(h uuid) RETURNS boolean LANGUAGE sql VOLATILE SET search_path=pg_catalog,family AS $$
 SELECT coalesce((SELECT clock_timestamp()>=x.observed_at FROM family.households x WHERE x.id=h),false);
$$;
-- One gate for every authorization decision in this household.
CREATE FUNCTION family.authority_sound(h uuid) RETURNS boolean LANGUAGE sql VOLATILE SET search_path=pg_catalog,family AS $$
 SELECT family.lineage_current() AND family.clock_sound(h);
$$;
-- The caller must already hold the exclusive household lock. Returns the trusted
-- time, or NULL when the clock moved back or the lineage is not current. The
-- watermark also advances when the caller later denies the request.
CREATE FUNCTION family.advance_clock(h uuid) RETURNS timestamptz LANGUAGE plpgsql VOLATILE SET search_path=pg_catalog,family AS $$
DECLARE t timestamptz:=clock_timestamp();
BEGIN
 IF NOT family.lineage_current() THEN RETURN NULL; END IF;
 UPDATE family.households SET observed_at=t WHERE id=h AND observed_at<=t;
 IF NOT FOUND THEN RETURN NULL; END IF;
 RETURN t;
END;
$$;
REVOKE ALL ON FUNCTION family.server_lineage(),family.current_epoch(),family.lineage_current(),family.clock_sound(uuid),family.authority_sound(uuid),family.advance_clock(uuid) FROM PUBLIC;
CREATE TABLE family.profiles(
 household_id uuid NOT NULL REFERENCES family.households(id),
 id uuid NOT NULL, PRIMARY KEY(household_id,id)
);
CREATE TABLE family.memberships(
 household_id uuid NOT NULL REFERENCES family.households(id),
 login name NOT NULL, PRIMARY KEY(household_id,login)
);
CREATE TABLE family.grants(
 household_id uuid NOT NULL, login name NOT NULL,
 scope_id uuid NOT NULL,
 profile_scope uuid GENERATED ALWAYS AS (NULLIF(scope_id,'00000000-0000-0000-0000-000000000000'::uuid)) STORED,
 class text NOT NULL CHECK(class IN ('schedule','task','note')),
 action text NOT NULL CHECK(action IN ('read','write')),
 starts_at timestamptz NOT NULL, expires_at timestamptz NOT NULL,
 revoked boolean NOT NULL DEFAULT false,
 -- A grant counts only in the epoch in which trusted authority confirmed it.
 authority_epoch bigint NOT NULL DEFAULT family.current_epoch() CHECK(authority_epoch>0),
 PRIMARY KEY(household_id,login,scope_id,class,action),
 FOREIGN KEY(household_id,login) REFERENCES family.memberships(household_id,login),
 FOREIGN KEY(household_id,profile_scope) REFERENCES family.profiles(household_id,id),
 CHECK(starts_at < expires_at)
);
-- Zero UUID denotes household-only permission, not a wildcard.
ALTER TABLE family.profiles ADD CHECK(id <> '00000000-0000-0000-0000-000000000000');
CREATE TABLE family.records(
 household_id uuid NOT NULL REFERENCES family.households(id),
 id uuid NOT NULL,
 kind text NOT NULL CHECK(kind IN ('appointment','event','task','note','reminder')),
 class text GENERATED ALWAYS AS (CASE WHEN kind='task' THEN 'task' WHEN kind='note' THEN 'note' ELSE 'schedule' END) STORED,
 scope_kind text NOT NULL CHECK(scope_kind IN ('household','child')),
 title text NOT NULL CHECK(octet_length(title) BETWEEN 1 AND 240 AND btrim(title) <> '' AND title !~ '[[:cntrl:]]'),
 due_at timestamptz,
 revision bigint NOT NULL DEFAULT 1 CHECK(revision>0),
 PRIMARY KEY(household_id,id),
 UNIQUE(household_id,id,scope_kind)
);
CREATE TABLE family.record_children(
 household_id uuid NOT NULL, record_id uuid NOT NULL, profile_id uuid NOT NULL,
 scope_kind text NOT NULL DEFAULT 'child' CHECK(scope_kind='child'),
 PRIMARY KEY(household_id,record_id,profile_id),
 FOREIGN KEY(household_id,record_id,scope_kind) REFERENCES family.records(household_id,id,scope_kind),
 FOREIGN KEY(household_id,profile_id) REFERENCES family.profiles(household_id,id)
);
CREATE TABLE family.links(
 household_id uuid NOT NULL, a uuid NOT NULL, b uuid NOT NULL,
 PRIMARY KEY(household_id,a,b), CHECK(a<b),
 FOREIGN KEY(household_id,a) REFERENCES family.records(household_id,id),
 FOREIGN KEY(household_id,b) REFERENCES family.records(household_id,id)
);
-- Provisioning operations serialize with protected writes at household granularity.
-- Fixture owner is trusted; these locks are not a substitute for production administration.
CREATE FUNCTION family.lock_household_change()
RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,family AS $$
BEGIN
 IF TG_OP='UPDATE' AND NEW.household_id<>OLD.household_id THEN
  RAISE EXCEPTION 'household reassignment forbidden' USING ERRCODE='23514';
 END IF;
 IF TG_OP='DELETE' THEN
  PERFORM 1 FROM family.households WHERE id=OLD.household_id FOR UPDATE;
  RETURN OLD;
 END IF;
 PERFORM 1 FROM family.households WHERE id=NEW.household_id FOR UPDATE;
 RETURN NEW;
END;
$$;
REVOKE ALL ON FUNCTION family.lock_household_change() FROM PUBLIC;
CREATE TRIGGER grants_lock BEFORE INSERT OR UPDATE OR DELETE ON family.grants
 FOR EACH ROW EXECUTE FUNCTION family.lock_household_change();
CREATE TRIGGER membership_lock BEFORE INSERT OR UPDATE OR DELETE ON family.memberships
 FOR EACH ROW EXECUTE FUNCTION family.lock_household_change();
CREATE TRIGGER scope_lock BEFORE INSERT OR UPDATE OR DELETE ON family.record_children
 FOR EACH ROW EXECUTE FUNCTION family.lock_household_change();
-- Child records and their associations must be committed together.
CREATE FUNCTION family.check_child_scope()
RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,family AS $$
DECLARE h uuid; r uuid;
BEGIN
 IF TG_TABLE_NAME='records' THEN
  h:=NEW.household_id; r:=NEW.id;
 ELSE
  h:=OLD.household_id; r:=OLD.record_id;
 END IF;
 IF EXISTS (SELECT 1 FROM family.records rec WHERE rec.household_id=h AND rec.id=r AND rec.scope_kind='child')
 AND NOT EXISTS (SELECT 1 FROM family.record_children c WHERE c.household_id=h AND c.record_id=r)
 THEN RAISE EXCEPTION 'child scope required' USING ERRCODE='23514'; END IF;
 RETURN NULL;
END;
$$;
REVOKE ALL ON FUNCTION family.check_child_scope() FROM PUBLIC;
CREATE CONSTRAINT TRIGGER record_scope_required AFTER INSERT OR UPDATE ON family.records
 DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION family.check_child_scope();
CREATE CONSTRAINT TRIGGER child_scope_preserved AFTER DELETE OR UPDATE ON family.record_children
 DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION family.check_child_scope();
-- Fixture login is a real database session_user, not a client-controlled setting.
-- SECURITY DEFINER reads protected tables; caller cannot supply a different principal.
CREATE FUNCTION family.can_access(h uuid,r uuid,requested_action text)
RETURNS boolean LANGUAGE sql VOLATILE SECURITY DEFINER
SET search_path=pg_catalog,family AS $$
 SELECT EXISTS (
  SELECT 1 FROM family.records rec
  WHERE rec.household_id=h AND rec.id=r
    AND requested_action IN ('read','write')
    AND EXISTS (SELECT 1 FROM family.memberships m WHERE m.household_id=h AND m.login=session_user)
    AND (
      (rec.scope_kind='household' AND EXISTS (
        SELECT 1 FROM family.grants g WHERE g.household_id=h AND g.login=session_user
          AND g.scope_id='00000000-0000-0000-0000-000000000000'
          AND g.class=rec.class AND g.action=requested_action AND NOT g.revoked
          AND g.starts_at<=clock_timestamp() AND clock_timestamp()<g.expires_at
      ))
      OR
      (rec.scope_kind='child' AND EXISTS (
        SELECT 1 FROM family.record_children c WHERE c.household_id=h AND c.record_id=r
      ) AND NOT EXISTS (
        SELECT 1 FROM family.record_children c WHERE c.household_id=h AND c.record_id=r
        AND NOT EXISTS (
          SELECT 1 FROM family.grants g WHERE g.household_id=h AND g.login=session_user
          AND g.scope_id=c.profile_id AND g.class=rec.class AND g.action=requested_action
          AND NOT g.revoked AND g.starts_at<=clock_timestamp() AND clock_timestamp()<g.expires_at
        )
      ))
    )
 );
$$;
REVOKE ALL ON FUNCTION family.can_access(uuid,uuid,text) FROM PUBLIC;
-- Statement-snapshot read policy. Older transaction snapshots are denied.
-- Write functions retain a separate fresh-clock, private authorization helper.
CREATE FUNCTION family.can_read(h uuid,r uuid)
RETURNS boolean LANGUAGE sql STABLE SECURITY DEFINER
SET search_path=pg_catalog,family AS $$
 SELECT EXISTS (
  SELECT 1 FROM family.records rec
  WHERE rec.household_id=h AND rec.id=r
    AND current_setting('transaction_isolation')='read committed'
    AND EXISTS (SELECT 1 FROM family.memberships m WHERE m.household_id=h AND m.login=session_user)
    AND (
      (rec.scope_kind='household' AND EXISTS (
        SELECT 1 FROM family.grants g WHERE g.household_id=h AND g.login=session_user
          AND g.scope_id='00000000-0000-0000-0000-000000000000'
          AND g.class=rec.class AND g.action='read' AND NOT g.revoked
          AND g.starts_at<=statement_timestamp() AND statement_timestamp()<g.expires_at
      ))
      OR
      (rec.scope_kind='child' AND EXISTS (
        SELECT 1 FROM family.record_children c WHERE c.household_id=h AND c.record_id=r
      ) AND NOT EXISTS (
        SELECT 1 FROM family.record_children c WHERE c.household_id=h AND c.record_id=r
        AND NOT EXISTS (
          SELECT 1 FROM family.grants g WHERE g.household_id=h AND g.login=session_user
          AND g.scope_id=c.profile_id AND g.class=rec.class AND g.action='read'
          AND NOT g.revoked AND g.starts_at<=statement_timestamp() AND statement_timestamp()<g.expires_at
        )
      ))
    )
 );
$$;
REVOKE ALL ON FUNCTION family.can_read(uuid,uuid) FROM PUBLIC;
ALTER TABLE family.records ENABLE ROW LEVEL SECURITY;
ALTER TABLE family.record_children ENABLE ROW LEVEL SECURITY;
ALTER TABLE family.links ENABLE ROW LEVEL SECURITY;
CREATE POLICY visible_records ON family.records FOR SELECT USING (family.can_read(household_id,id));
CREATE POLICY visible_children ON family.record_children FOR SELECT USING (family.can_read(household_id,record_id));
CREATE POLICY visible_links ON family.links FOR SELECT USING (
 family.can_read(household_id,a) AND family.can_read(household_id,b)
);
-- Deliberately no direct INSERT/UPDATE/DELETE permission for fixture logins.
-- One atomic compare-and-swap. No distinction between hidden, absent or stale.
CREATE FUNCTION family.update_record(h uuid,r uuid,expected bigint,new_title text,new_due timestamptz)
RETURNS bigint LANGUAGE plpgsql VOLATILE SECURITY DEFINER
SET search_path=pg_catalog,family AS $$
DECLARE next_revision bigint;
BEGIN
 -- Do not accept a transaction snapshot predating a concurrent grant change.
 IF current_setting('transaction_isolation')<>'read committed' THEN
  RAISE EXCEPTION 'read committed required' USING ERRCODE='25000';
 END IF;
 -- Fail before taking a lock on another household.
 IF NOT EXISTS (SELECT 1 FROM family.memberships m WHERE m.household_id=h AND m.login=session_user)
 THEN RETURN NULL; END IF;
 PERFORM 1 FROM family.households WHERE id=h FOR SHARE;
 -- Fresh command snapshot after waiting for membership/grant/scope mutations.
 UPDATE family.records rec
 SET title=new_title,due_at=new_due,revision=rec.revision+1
 WHERE rec.household_id=h AND rec.id=r AND rec.revision=expected
   AND rec.revision<9223372036854775807
   AND family.can_access(h,r,'read') AND family.can_access(h,r,'write')
 RETURNING rec.revision INTO next_revision;
 RETURN next_revision;
END;
$$;
REVOKE ALL ON FUNCTION family.update_record(uuid,uuid,bigint,text,timestamptz) FROM PUBLIC;
GRANT USAGE ON SCHEMA family TO family_fixture_owner_a,family_fixture_child_a,family_fixture_owner_b;
GRANT SELECT ON family.records,family.record_children,family.links TO family_fixture_owner_a,family_fixture_child_a,family_fixture_owner_b;
GRANT EXECUTE ON FUNCTION family.can_read(uuid,uuid),family.update_record(uuid,uuid,bigint,text,timestamptz) TO family_fixture_owner_a,family_fixture_child_a,family_fixture_owner_b;
-- Invoker functions keep existing row policies active; no principal overrides.
-- Return at most page_size+1 visible records for continuation detection.
CREATE FUNCTION family.record_page(h uuid, child uuid, after_id uuid, page_size integer)
RETURNS TABLE(id uuid,kind text,scope_kind text,profile_ids uuid[],revision bigint,title text,due_at timestamptz)
LANGUAGE sql STABLE SECURITY INVOKER SET search_path=pg_catalog,family AS $$
 SELECT r.id,r.kind,r.scope_kind,
 ARRAY(SELECT c.profile_id FROM family.record_children c
       WHERE c.household_id=r.household_id AND c.record_id=r.id ORDER BY c.profile_id),
 r.revision,r.title,r.due_at
 FROM family.records r
 WHERE r.household_id=h AND (after_id IS NULL OR r.id>after_id)
 AND (child IS NULL OR EXISTS(SELECT 1 FROM family.record_children c
      WHERE c.household_id=r.household_id AND c.record_id=r.id AND c.profile_id=child))
 AND page_size BETWEEN 1 AND 50
 ORDER BY r.id LIMIT CASE WHEN page_size BETWEEN 1 AND 50 THEN page_size+1 ELSE 0 END;
$$;
CREATE FUNCTION family.related_page(h uuid, source_id uuid, after_id uuid, page_size integer)
RETURNS TABLE(id uuid,kind text,scope_kind text,profile_ids uuid[],revision bigint,title text,due_at timestamptz)
LANGUAGE sql STABLE SECURITY INVOKER SET search_path=pg_catalog,family AS $$
 SELECT r.id,r.kind,r.scope_kind,
 ARRAY(SELECT c.profile_id FROM family.record_children c
       WHERE c.household_id=r.household_id AND c.record_id=r.id ORDER BY c.profile_id),
 r.revision,r.title,r.due_at
 FROM family.records r
 WHERE r.household_id=h AND (after_id IS NULL OR r.id>after_id)
 AND EXISTS(SELECT 1 FROM family.links l WHERE l.household_id=h
   AND ((l.a=source_id AND l.b=r.id) OR (l.b=source_id AND l.a=r.id)))
 AND page_size BETWEEN 1 AND 50
 ORDER BY r.id LIMIT CASE WHEN page_size BETWEEN 1 AND 50 THEN page_size+1 ELSE 0 END;
$$;
REVOKE ALL ON FUNCTION family.record_page(uuid,uuid,uuid,integer),family.related_page(uuid,uuid,uuid,integer) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION family.record_page(uuid,uuid,uuid,integer),family.related_page(uuid,uuid,uuid,integer)
 TO family_fixture_owner_a,family_fixture_child_a,family_fixture_owner_b;
-- Protected record creation. No client-selected record ID or direct table write.
-- Sharing Passes: separate authorization source, fixture-only identity attestations.
CREATE TABLE family.sharing_accounts(login name PRIMARY KEY,active boolean NOT NULL DEFAULT true);
CREATE TABLE family.sharing_admins(
 household_id uuid NOT NULL REFERENCES family.households(id),login name NOT NULL REFERENCES family.sharing_accounts(login),
 PRIMARY KEY(household_id,login)
);
CREATE TABLE family.sharing_step_up(
 household_id uuid NOT NULL REFERENCES family.households(id),login name NOT NULL REFERENCES family.sharing_accounts(login),
 verified_at timestamptz NOT NULL,PRIMARY KEY(household_id,login)
);
CREATE TABLE family.sharing_passes(
 household_id uuid NOT NULL REFERENCES family.households(id),id uuid NOT NULL,
 issuer name NOT NULL REFERENCES family.sharing_accounts(login),recipient name NOT NULL REFERENCES family.sharing_accounts(login),
 offered_at timestamptz NOT NULL,offer_expires timestamptz NOT NULL,access_expires timestamptz NOT NULL,
 state text NOT NULL CHECK(state IN ('pending','accepted','revoked')),revision bigint NOT NULL CHECK(revision BETWEEN 1 AND 3),
 changed_at timestamptz NOT NULL,PRIMARY KEY(household_id,id),
 CHECK(issuer<>recipient),CHECK(offered_at<offer_expires AND offer_expires<access_expires),
 CHECK(offer_expires<=offered_at+interval '24 hours' AND access_expires<=offered_at+interval '30 days')
);
CREATE TABLE family.sharing_selections(
 household_id uuid NOT NULL,pass_id uuid NOT NULL,child uuid NOT NULL,
 class text NOT NULL CHECK(class IN ('schedule','task','note')),can_edit boolean NOT NULL,
 PRIMARY KEY(household_id,pass_id,child,class),
 FOREIGN KEY(household_id,pass_id) REFERENCES family.sharing_passes(household_id,id),
 FOREIGN KEY(household_id,child) REFERENCES family.profiles(household_id,id)
);
ALTER TABLE family.sharing_accounts ENABLE ROW LEVEL SECURITY;
ALTER TABLE family.sharing_admins ENABLE ROW LEVEL SECURITY;
ALTER TABLE family.sharing_step_up ENABLE ROW LEVEL SECURITY;
ALTER TABLE family.sharing_passes ENABLE ROW LEVEL SECURITY;
ALTER TABLE family.sharing_selections ENABLE ROW LEVEL SECURITY;
REVOKE ALL ON family.sharing_accounts,family.sharing_admins,family.sharing_step_up,family.sharing_passes,family.sharing_selections FROM PUBLIC;
CREATE TRIGGER sharing_admin_lock BEFORE INSERT OR UPDATE OR DELETE ON family.sharing_admins FOR EACH ROW EXECUTE FUNCTION family.lock_household_change();
CREATE TRIGGER sharing_step_lock BEFORE INSERT OR UPDATE OR DELETE ON family.sharing_step_up FOR EACH ROW EXECUTE FUNCTION family.lock_household_change();
CREATE TRIGGER sharing_pass_lock BEFORE INSERT OR UPDATE OR DELETE ON family.sharing_passes FOR EACH ROW EXECUTE FUNCTION family.lock_household_change();
CREATE TRIGGER sharing_selection_lock BEFORE INSERT OR UPDATE OR DELETE ON family.sharing_selections FOR EACH ROW EXECUTE FUNCTION family.lock_household_change();
CREATE FUNCTION family.sharing_admin(h uuid,who name) RETURNS boolean LANGUAGE sql STABLE SET search_path=pg_catalog,family AS $$
 SELECT EXISTS(SELECT 1 FROM family.sharing_admins a JOIN family.memberships m USING(household_id,login)
 WHERE a.household_id=h AND a.login=who AND EXISTS(SELECT 1 FROM family.sharing_accounts x WHERE x.login=who AND x.active));
$$;
CREATE FUNCTION family.sharing_fresh(h uuid,t timestamptz) RETURNS boolean LANGUAGE sql STABLE SET search_path=pg_catalog,family AS $$
 SELECT family.authority_sound(h) AND EXISTS(SELECT 1 FROM family.sharing_step_up s WHERE s.household_id=h AND s.login=session_user
 AND s.verified_at<=t AND s.verified_at>=t-interval '300 seconds' AND EXISTS(SELECT 1 FROM family.sharing_accounts a WHERE a.login=session_user AND a.active));
$$;
CREATE FUNCTION family.sharing_supported(h uuid,p uuid,t timestamptz) RETURNS boolean LANGUAGE sql STABLE SET search_path=pg_catalog,family AS $$
 SELECT EXISTS(SELECT 1 FROM family.sharing_passes i WHERE i.household_id=h AND i.id=p
 AND family.sharing_admin(h,i.issuer) AND EXISTS(SELECT 1 FROM family.sharing_accounts a WHERE a.login=i.recipient AND a.active)
 AND EXISTS(SELECT 1 FROM family.sharing_selections s WHERE s.household_id=h AND s.pass_id=p)
 AND NOT EXISTS(SELECT 1 FROM family.sharing_selections s CROSS JOIN (VALUES('read'),('write')) req(action)
 WHERE s.household_id=h AND s.pass_id=p AND (req.action='read' OR s.can_edit)
 AND NOT EXISTS(SELECT 1 FROM family.grants g WHERE g.household_id=h AND g.login=i.issuer AND g.scope_id=s.child
 AND g.class=s.class AND g.action=req.action AND NOT g.revoked AND g.authority_epoch=family.current_epoch()
 AND g.starts_at<=t AND g.expires_at>=i.access_expires)));
$$;
CREATE FUNCTION family.pass_covers(h uuid,p uuid,scopes uuid[],cls text,requested text)
RETURNS boolean LANGUAGE sql STABLE SET search_path=pg_catalog,family AS $$
 SELECT coalesce(cardinality(scopes)>0 AND requested IN ('read','write') AND NOT EXISTS(
 SELECT 1 FROM unnest(scopes) x WHERE NOT EXISTS(
 SELECT 1 FROM family.sharing_selections s WHERE s.household_id=h AND s.pass_id=p AND s.child=x
 AND s.class=cls AND (requested='read' OR s.can_edit))),false);
$$;
REVOKE ALL ON FUNCTION family.pass_covers(uuid,uuid,uuid[],text,text) FROM PUBLIC;
-- A complete source must provide read and, for a write, write over every scope.
-- Private helper called inside existing definer boundaries; never exposes arbitrary principals.
CREATE FUNCTION family.scope_permitted(h uuid,scopes uuid[],cls text,requested text,t timestamptz)
RETURNS boolean LANGUAGE sql STABLE SET search_path=pg_catalog,family AS $$
 SELECT coalesce(cardinality(scopes)>0 AND requested IN ('read','write') AND family.authority_sound(h)
 AND EXISTS(SELECT 1 FROM family.memberships m WHERE m.household_id=h AND m.login=session_user)
 AND NOT EXISTS(SELECT 1 FROM family.sharing_accounts a WHERE a.login=session_user AND NOT a.active)
 AND (
 NOT EXISTS(SELECT 1 FROM unnest(scopes) x CROSS JOIN (VALUES('read'),('write')) req(action)
 WHERE (req.action='read' OR requested='write') AND NOT EXISTS(
 SELECT 1 FROM family.grants g WHERE g.household_id=h AND g.login=session_user AND g.scope_id=x
 AND g.class=cls AND g.action=req.action AND NOT g.revoked AND g.authority_epoch=family.current_epoch()
 AND g.starts_at<=t AND t<g.expires_at))
 OR EXISTS(SELECT 1 FROM family.sharing_passes i WHERE i.household_id=h AND i.recipient=session_user
 AND i.state='accepted' AND i.changed_at<=t AND t<i.access_expires AND family.sharing_supported(h,i.id,t)
 AND family.pass_covers(h,i.id,scopes,cls,requested))
 ),false);
$$;
REVOKE ALL ON FUNCTION family.sharing_admin(uuid,name),family.sharing_fresh(uuid,timestamptz),family.sharing_supported(uuid,uuid,timestamptz),family.scope_permitted(uuid,uuid[],text,text,timestamptz) FROM PUBLIC;
CREATE OR REPLACE FUNCTION family.can_access(h uuid,r uuid,requested_action text)
RETURNS boolean LANGUAGE sql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,family AS $$
 SELECT EXISTS(SELECT 1 FROM family.records rec WHERE rec.household_id=h AND rec.id=r AND
 family.scope_permitted(h,CASE WHEN rec.scope_kind='household' THEN ARRAY['00000000-0000-0000-0000-000000000000'::uuid]
 ELSE ARRAY(SELECT c.profile_id FROM family.record_children c WHERE c.household_id=h AND c.record_id=r) END,rec.class,requested_action,clock_timestamp()));
$$;
CREATE OR REPLACE FUNCTION family.can_read(h uuid,r uuid)
RETURNS boolean LANGUAGE sql STABLE SECURITY DEFINER SET search_path=pg_catalog,family AS $$
 SELECT current_setting('transaction_isolation')='read committed' AND EXISTS(SELECT 1 FROM family.records rec WHERE rec.household_id=h AND rec.id=r AND
 family.scope_permitted(h,CASE WHEN rec.scope_kind='household' THEN ARRAY['00000000-0000-0000-0000-000000000000'::uuid]
 ELSE ARRAY(SELECT c.profile_id FROM family.record_children c WHERE c.household_id=h AND c.record_id=r) END,rec.class,'read',statement_timestamp()));
$$;
-- Irreversible invalidation on trusted authority withdrawal. No pass reactivation.
CREATE FUNCTION family.sharing_cascade() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,family AS $$
DECLARE h uuid; t timestamptz:=clock_timestamp();
BEGIN
 IF TG_OP='DELETE' THEN h:=OLD.household_id; ELSE h:=NEW.household_id; END IF;
 UPDATE family.sharing_passes i SET state='revoked',revision=i.revision+1,changed_at=t
 WHERE i.household_id=h AND i.state IN ('pending','accepted')
 AND NOT family.sharing_supported(h,i.id,t);
 RETURN NULL;
END;
$$;
REVOKE ALL ON FUNCTION family.sharing_cascade() FROM PUBLIC;
CREATE TRIGGER cascade_grant AFTER INSERT OR UPDATE OR DELETE ON family.grants FOR EACH ROW EXECUTE FUNCTION family.sharing_cascade();
CREATE TRIGGER cascade_admin AFTER INSERT OR UPDATE OR DELETE ON family.sharing_admins FOR EACH ROW EXECUTE FUNCTION family.sharing_cascade();
CREATE TRIGGER cascade_membership AFTER DELETE OR UPDATE ON family.memberships FOR EACH ROW EXECUTE FUNCTION family.sharing_cascade();
-- Trusted fixture account and attestation provisioning is NOT a public API.
CREATE FUNCTION family.offer_pass(h uuid,recipient name,children uuid[],classes text[],edits boolean[],offer_seconds integer,access_seconds integer,confirmed boolean)
RETURNS uuid LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,family AS $$
DECLARE p uuid:=gen_random_uuid(); t timestamptz;
BEGIN
 IF current_setting('transaction_isolation')<>'read committed' OR confirmed IS DISTINCT FROM true
 OR recipient IS NULL OR recipient=session_user OR children IS NULL OR classes IS NULL OR edits IS NULL
 OR cardinality(children) NOT BETWEEN 1 AND 16 OR cardinality(children)<>cardinality(classes) OR cardinality(children)<>cardinality(edits)
 OR array_ndims(children)<>1 OR array_ndims(classes)<>1 OR array_ndims(edits)<>1
 OR offer_seconds IS NULL OR access_seconds IS NULL OR offer_seconds NOT BETWEEN 1 AND 86400
 OR access_seconds<=offer_seconds OR access_seconds>2592000 THEN RETURN NULL; END IF;
 IF EXISTS(SELECT 1 FROM unnest(children,classes,edits) s(child,cls,edit) WHERE child IS NULL OR cls IS NULL OR cls NOT IN ('schedule','task','note') OR edit IS NULL OR child='00000000-0000-0000-0000-000000000000')
 OR (SELECT count(DISTINCT (child,cls)) FROM unnest(children,classes) s(child,cls))<>cardinality(children) THEN RETURN NULL; END IF;
 IF NOT family.sharing_admin(h,session_user) THEN RETURN NULL; END IF;
 PERFORM 1 FROM family.households WHERE id=h FOR UPDATE;
 t:=family.advance_clock(h);
 IF t IS NULL OR NOT family.sharing_admin(h,session_user) OR NOT family.sharing_fresh(h,t)
 OR NOT EXISTS(SELECT 1 FROM family.sharing_accounts a WHERE a.login=recipient AND a.active)
 OR EXISTS(SELECT 1 FROM unnest(children) x WHERE NOT EXISTS(SELECT 1 FROM family.profiles c WHERE c.household_id=h AND c.id=x))
 OR (SELECT count(*) FROM family.sharing_passes i WHERE i.household_id=h)>=64
 OR EXISTS(SELECT 1 FROM family.sharing_passes i WHERE i.household_id=h AND i.recipient=offer_pass.recipient
 AND ((i.state='pending' AND t<i.offer_expires) OR (i.state='accepted' AND t<i.access_expires))) THEN RETURN NULL; END IF;
 IF EXISTS(SELECT 1 FROM unnest(children,classes,edits) s(child,cls,edit) CROSS JOIN (VALUES('read'),('write')) req(action)
 WHERE (req.action='read' OR edit) AND NOT EXISTS(SELECT 1 FROM family.grants g WHERE g.household_id=h AND g.login=session_user AND g.scope_id=child
 AND g.class=cls AND g.action=req.action AND NOT g.revoked AND g.authority_epoch=family.current_epoch()
 AND g.starts_at<=t AND g.expires_at>=t+make_interval(secs=>access_seconds))) THEN RETURN NULL; END IF;
 INSERT INTO family.sharing_passes VALUES(h,p,session_user,recipient,t,t+make_interval(secs=>offer_seconds),t+make_interval(secs=>access_seconds),'pending',1,t);
 INSERT INTO family.sharing_selections SELECT h,p,child,cls,edit FROM unnest(children,classes,edits) s(child,cls,edit);
 RETURN p;
END;
$$;
CREATE FUNCTION family.pass_status(h uuid,p uuid) RETURNS jsonb LANGUAGE sql STABLE SECURITY DEFINER SET search_path=pg_catalog,family AS $$
 SELECT jsonb_build_object('id',i.id,'revision',i.revision,'state',CASE WHEN (i.state='pending' AND statement_timestamp()>=i.offer_expires) OR (i.state='accepted' AND statement_timestamp()>=i.access_expires) THEN 'expired' ELSE i.state END,
 'offer_expires',i.offer_expires,'access_expires',i.access_expires,'selections',(SELECT jsonb_agg(jsonb_build_object('child',s.child,'class',s.class,'can_edit',s.can_edit) ORDER BY s.child,s.class) FROM family.sharing_selections s WHERE s.household_id=h AND s.pass_id=p))
 FROM family.sharing_passes i WHERE i.household_id=h AND i.id=p AND current_setting('transaction_isolation')='read committed'
 AND family.sharing_fresh(h,statement_timestamp()) AND (i.recipient=session_user OR family.sharing_admin(h,session_user));
$$;
CREATE FUNCTION family.accept_pass(h uuid,p uuid,expected bigint,confirmed boolean) RETURNS bigint LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,family AS $$
DECLARE i family.sharing_passes%ROWTYPE; t timestamptz;
BEGIN
 IF current_setting('transaction_isolation')<>'read committed' OR confirmed IS DISTINCT FROM true OR expected IS DISTINCT FROM 1::bigint
 OR NOT EXISTS(SELECT 1 FROM family.sharing_passes x WHERE x.household_id=h AND x.id=p AND x.recipient=session_user) THEN RETURN NULL; END IF;
 PERFORM 1 FROM family.households WHERE id=h FOR UPDATE;
 t:=family.advance_clock(h);
 SELECT * INTO i FROM family.sharing_passes WHERE household_id=h AND id=p;
 IF NOT FOUND OR t IS NULL OR i.recipient<>session_user OR i.state<>'pending' OR i.revision<>expected OR t>=i.offer_expires
 OR NOT family.sharing_fresh(h,t) OR NOT family.sharing_supported(h,p,t) THEN RETURN NULL; END IF;
 INSERT INTO family.memberships VALUES(h,session_user) ON CONFLICT DO NOTHING;
 UPDATE family.sharing_passes SET state='accepted',revision=2,changed_at=t WHERE household_id=h AND id=p;
 RETURN 2;
END;
$$;
CREATE FUNCTION family.revoke_pass(h uuid,p uuid,expected bigint) RETURNS bigint LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,family AS $$
DECLARE i family.sharing_passes%ROWTYPE; t timestamptz;
BEGIN
 IF current_setting('transaction_isolation')<>'read committed' OR NOT EXISTS(SELECT 1 FROM family.sharing_passes x WHERE x.household_id=h AND x.id=p AND (x.recipient=session_user OR family.sharing_admin(h,session_user))) THEN RETURN NULL; END IF;
 PERFORM 1 FROM family.households WHERE id=h FOR UPDATE;
 t:=family.advance_clock(h); SELECT * INTO i FROM family.sharing_passes WHERE household_id=h AND id=p;
 IF NOT FOUND OR t IS NULL OR NOT family.sharing_fresh(h,t) OR (i.recipient<>session_user AND NOT family.sharing_admin(h,session_user))
 OR expected IS DISTINCT FROM i.revision OR i.state='revoked' THEN RETURN NULL; END IF;
 UPDATE family.sharing_passes SET state='revoked',revision=i.revision+1,changed_at=t WHERE household_id=h AND id=p;
 RETURN i.revision+1;
END;
$$;
REVOKE ALL ON FUNCTION family.offer_pass(uuid,name,uuid[],text[],boolean[],integer,integer,boolean),family.pass_status(uuid,uuid),family.accept_pass(uuid,uuid,bigint,boolean),family.revoke_pass(uuid,uuid,bigint) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION family.offer_pass(uuid,name,uuid[],text[],boolean[],integer,integer,boolean),family.pass_status(uuid,uuid),family.accept_pass(uuid,uuid,bigint,boolean),family.revoke_pass(uuid,uuid,bigint) TO family_fixture_owner_a,family_fixture_child_a,family_fixture_owner_b;

-- Trusted fixture deactivation and membership withdrawal. No client grants authority.
CREATE FUNCTION family.sharing_account_lock() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,family AS $$
BEGIN
 IF NEW.login<>OLD.login THEN RAISE EXCEPTION 'account reassignment forbidden' USING ERRCODE='23514'; END IF;
 IF NEW.active IS DISTINCT FROM OLD.active THEN
  PERFORM 1 FROM family.households ORDER BY id FOR UPDATE;
 END IF;
 RETURN NEW;
END;
$$;
CREATE FUNCTION family.sharing_account_withdraw() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,family AS $$
BEGIN
 IF OLD.active AND NOT NEW.active THEN
  UPDATE family.sharing_passes SET state='revoked',revision=revision+1,changed_at=clock_timestamp()
   WHERE state IN ('pending','accepted') AND (issuer=NEW.login OR recipient=NEW.login);
  UPDATE family.grants SET revoked=true WHERE login=NEW.login AND NOT revoked;
  DELETE FROM family.sharing_step_up WHERE login=NEW.login;
  DELETE FROM family.sharing_admins WHERE login=NEW.login;
 END IF;
 RETURN NULL;
END;
$$;
CREATE FUNCTION family.sharing_member_withdraw() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,family AS $$
BEGIN
 IF TG_OP='UPDATE' AND NEW.login=OLD.login AND NEW.household_id=OLD.household_id THEN RETURN NULL; END IF;
 UPDATE family.sharing_passes SET state='revoked',revision=revision+1,changed_at=clock_timestamp()
 WHERE household_id=OLD.household_id AND state IN ('pending','accepted') AND (recipient=OLD.login OR issuer=OLD.login);
 DELETE FROM family.sharing_step_up WHERE household_id=OLD.household_id AND login=OLD.login;
 DELETE FROM family.sharing_admins WHERE household_id=OLD.household_id AND login=OLD.login;
 RETURN NULL;
END;
$$;
REVOKE ALL ON FUNCTION family.sharing_account_lock(),family.sharing_account_withdraw(),family.sharing_member_withdraw() FROM PUBLIC;
CREATE TRIGGER sharing_account_lock BEFORE UPDATE ON family.sharing_accounts FOR EACH ROW EXECUTE FUNCTION family.sharing_account_lock();
CREATE TRIGGER sharing_account_withdraw AFTER UPDATE ON family.sharing_accounts FOR EACH ROW EXECUTE FUNCTION family.sharing_account_withdraw();
CREATE TRIGGER sharing_member_withdraw AFTER DELETE OR UPDATE ON family.memberships FOR EACH ROW EXECUTE FUNCTION family.sharing_member_withdraw();
-- A bounded review projection. No hidden pass counts or record contents.
CREATE FUNCTION family.access_review(h uuid) RETURNS jsonb LANGUAGE sql STABLE SECURITY DEFINER SET search_path=pg_catalog,family AS $$
 SELECT CASE WHEN current_setting('transaction_isolation')='read committed' AND family.sharing_fresh(h,statement_timestamp())
 THEN coalesce((SELECT jsonb_agg(entry ORDER BY id) FROM (
 SELECT i.id,family.pass_status(h,i.id)||jsonb_build_object('issuer',i.issuer,'recipient',i.recipient) AS entry
 FROM family.sharing_passes i WHERE i.household_id=h
 AND (i.recipient=session_user OR family.sharing_admin(h,session_user)) ORDER BY i.id LIMIT 64
 ) v),'[]'::jsonb) ELSE NULL END;
$$;
CREATE FUNCTION family.privacy_preview(h uuid,p uuid) RETURNS jsonb LANGUAGE sql STABLE SECURITY DEFINER SET search_path=pg_catalog,family AS $$
 SELECT coalesce((SELECT jsonb_agg(jsonb_build_object('id',r.id,'kind',r.kind,'revision',r.revision,'can_edit',
 family.pass_covers(h,p,r.scopes,r.class,'write')) ORDER BY r.id) FROM (
 SELECT rec.id,rec.kind,rec.class,rec.revision,ARRAY(SELECT c.profile_id FROM family.record_children c WHERE c.household_id=h AND c.record_id=rec.id) AS scopes
 FROM family.records rec WHERE rec.household_id=h AND rec.scope_kind='child' AND family.can_read(h,rec.id)
 ) r WHERE family.pass_covers(h,p,r.scopes,r.class,'read')),'[]'::jsonb)
 FROM family.sharing_passes i WHERE i.household_id=h AND i.id=p AND i.issuer=session_user AND i.state='pending'
 AND current_setting('transaction_isolation')='read committed' AND statement_timestamp()<i.offer_expires
 AND family.sharing_fresh(h,statement_timestamp()) AND family.sharing_supported(h,p,statement_timestamp());
$$;
REVOKE ALL ON FUNCTION family.access_review(uuid),family.privacy_preview(uuid,uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION family.access_review(uuid),family.privacy_preview(uuid,uuid) TO family_fixture_owner_a,family_fixture_child_a,family_fixture_owner_b;

CREATE FUNCTION family.create_record(h uuid,new_kind text,new_scope text,children uuid[],new_title text,new_due timestamptz)
RETURNS uuid LANGUAGE plpgsql VOLATILE SECURITY DEFINER
SET search_path=pg_catalog,family AS $$
DECLARE new_id uuid; record_class text; scopes uuid[]; zero_id constant uuid:='00000000-0000-0000-0000-000000000000';
BEGIN
 IF current_setting('transaction_isolation')<>'read committed' THEN
  RAISE EXCEPTION 'read committed required' USING ERRCODE='25000';
 END IF;
 IF children IS NULL OR (cardinality(children)>0 AND array_ndims(children)<>1) THEN RETURN NULL; END IF;
 IF h IS NULL OR new_kind IS NULL OR new_kind NOT IN ('appointment','event','task','note','reminder')
 OR new_scope IS NULL OR new_scope NOT IN ('household','child')
 OR cardinality(children)>64 OR array_position(children,NULL) IS NOT NULL
 OR (new_scope='household' AND cardinality(children)<>0)
 OR (new_scope='child' AND cardinality(children)=0)
 OR zero_id=ANY(children)
 OR (SELECT count(DISTINCT x) FROM unnest(children) x)<>cardinality(children)
 OR new_title IS NULL OR octet_length(new_title) NOT BETWEEN 1 AND 240
 OR btrim(new_title)='' OR new_title ~ '[[:cntrl:]]'
 OR (new_due IS NOT NULL AND (NOT isfinite(new_due) OR new_due<'1970-01-01 UTC'::timestamptz OR new_due>'9999-12-31 23:59:59 UTC'::timestamptz OR new_due<>date_trunc('second',new_due)))
 THEN RETURN NULL; END IF;
 IF NOT EXISTS (SELECT 1 FROM family.memberships m WHERE m.household_id=h AND m.login=session_user)
 THEN RETURN NULL; END IF;
 -- Exclusive lock serializes new records and scope/grant changes.
 PERFORM 1 FROM family.households WHERE id=h FOR UPDATE;
 IF NOT FOUND OR NOT EXISTS (SELECT 1 FROM family.memberships m WHERE m.household_id=h AND m.login=session_user)
 THEN RETURN NULL; END IF;
 IF family.advance_clock(h) IS NULL THEN RETURN NULL; END IF;
 record_class:=CASE WHEN new_kind='task' THEN 'task' WHEN new_kind='note' THEN 'note' ELSE 'schedule' END;
 scopes:=CASE WHEN new_scope='household' THEN ARRAY[zero_id] ELSE children END;
 IF EXISTS(SELECT 1 FROM unnest(children) x WHERE NOT EXISTS(SELECT 1 FROM family.profiles p WHERE p.household_id=h AND p.id=x))
 OR NOT family.scope_permitted(h,scopes,record_class,'write',clock_timestamp())
 THEN RETURN NULL; END IF;
 IF (SELECT count(*) FROM family.records r WHERE r.household_id=h)>=256 THEN RETURN NULL; END IF;
 new_id:=gen_random_uuid();
 INSERT INTO family.records(household_id,id,kind,scope_kind,title,due_at)
 VALUES(h,new_id,new_kind,new_scope,new_title,new_due);
 INSERT INTO family.record_children(household_id,record_id,profile_id)
 SELECT h,new_id,x FROM unnest(children) x;
 RETURN new_id;
END;
$$;
REVOKE ALL ON FUNCTION family.create_record(uuid,text,text,uuid[],text,timestamptz) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION family.create_record(uuid,text,text,uuid[],text,timestamptz)
 TO family_fixture_owner_a,family_fixture_child_a,family_fixture_owner_b;
-- Bounded graph projection under existing invoker RLS. No principal override.
CREATE FUNCTION family.record_graph(h uuid,root_id uuid,child uuid,max_depth integer,node_limit integer)
RETURNS jsonb LANGUAGE plpgsql STABLE SECURITY INVOKER
SET search_path=pg_catalog,family AS $$
DECLARE
 visible jsonb; visible_edges jsonb; visible_count integer;
 seen uuid[]; distances integer[]; pos integer:=1; current_id uuid; current_depth integer; neighbor uuid;
 result_nodes jsonb:='[]'::jsonb; result_edges jsonb; truncated boolean:=false;
BEGIN
 IF h IS NULL OR root_id IS NULL OR max_depth IS NULL OR node_limit IS NULL
 OR max_depth NOT BETWEEN 1 AND 3 OR node_limit NOT BETWEEN 1 AND 32 THEN RETURN NULL; END IF;
 -- Materialize only readable, child-filtered records and edges with two visible
 -- endpoints in one command. Never traverse an excluded intermediate record.
 WITH nodes AS MATERIALIZED (
  SELECT r.id,r.kind,r.scope_kind,
   ARRAY(SELECT c.profile_id FROM family.record_children c
    WHERE c.household_id=r.household_id AND c.record_id=r.id ORDER BY c.profile_id) AS profile_ids,
   r.revision,r.title,r.due_at
  FROM family.records r WHERE r.household_id=h
   AND (child IS NULL OR EXISTS(SELECT 1 FROM family.record_children c
     WHERE c.household_id=r.household_id AND c.record_id=r.id AND c.profile_id=child))
  ORDER BY r.id LIMIT 257
 ), edges AS MATERIALIZED (
  SELECT l.a,l.b FROM family.links l JOIN nodes na ON na.id=l.a JOIN nodes nb ON nb.id=l.b
  WHERE l.household_id=h
 )
 SELECT coalesce((SELECT jsonb_object_agg(n.id::text,to_jsonb(n)) FROM nodes n),'{}'::jsonb),
        coalesce((SELECT jsonb_agg(jsonb_build_array(e.a,e.b) ORDER BY e.a,e.b) FROM edges e),'[]'::jsonb),
        (SELECT count(*)::integer FROM nodes)
 INTO visible,visible_edges,visible_count;
 IF visible_count>256 OR NOT (visible ? root_id::text) THEN RETURN NULL; END IF;
 seen:=ARRAY[root_id]; distances:=ARRAY[0];
 WHILE pos<=cardinality(seen) LOOP
  current_id:=seen[pos]; current_depth:=distances[pos];
  result_nodes:=result_nodes||jsonb_build_array(jsonb_build_object('record',visible->current_id::text,'distance',current_depth));
  IF current_depth<max_depth THEN
   FOR neighbor IN
    SELECT DISTINCT (CASE WHEN e->>0=current_id::text THEN e->>1 ELSE e->>0 END)::uuid
    FROM jsonb_array_elements(visible_edges) e
    WHERE e->>0=current_id::text OR e->>1=current_id::text
    ORDER BY 1
   LOOP
    IF NOT neighbor=ANY(seen) THEN
     IF cardinality(seen)>=node_limit THEN truncated:=true;
     ELSE seen:=array_append(seen,neighbor); distances:=array_append(distances,current_depth+1);
     END IF;
    END IF;
   END LOOP;
  END IF;
  pos:=pos+1;
 END LOOP;
 SELECT coalesce(jsonb_agg(e ORDER BY (e->>0)::uuid,(e->>1)::uuid),'[]'::jsonb) INTO result_edges
 FROM jsonb_array_elements(visible_edges) e
 WHERE (e->>0)::uuid=ANY(seen) AND (e->>1)::uuid=ANY(seen);
 RETURN jsonb_build_object('nodes',result_nodes,'edges',result_edges,'truncated',truncated);
END;
$$;
REVOKE ALL ON FUNCTION family.record_graph(uuid,uuid,uuid,integer,integer) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION family.record_graph(uuid,uuid,uuid,integer,integer)
 TO family_fixture_owner_a,family_fixture_child_a,family_fixture_owner_b;
-- One response envelope distinguishes inaccessible origin from visible empty page.
-- Invoker RLS remains active. Authorization timing under concurrent changes
-- still follows the existing volatile can_access policy.
CREATE FUNCTION family.related_result(h uuid,source_id uuid,after_id uuid,page_size integer)
RETURNS jsonb LANGUAGE sql STABLE SECURITY INVOKER SET search_path=pg_catalog,family AS $$
 WITH origin AS MATERIALIZED (
  SELECT r.id FROM family.records r
  WHERE r.household_id=h AND r.id=source_id AND page_size BETWEEN 1 AND 50
 ), page AS MATERIALIZED (
  SELECT r.id,r.kind,r.scope_kind,
   ARRAY(SELECT c.profile_id FROM family.record_children c
    WHERE c.household_id=r.household_id AND c.record_id=r.id ORDER BY c.profile_id) AS profile_ids,
   r.revision,r.title,r.due_at
  FROM origin o
  JOIN family.links l ON l.household_id=h AND (l.a=o.id OR l.b=o.id)
  JOIN family.records r ON r.household_id=h AND r.id=CASE WHEN l.a=o.id THEN l.b ELSE l.a END
  WHERE after_id IS NULL OR r.id>after_id
  ORDER BY r.id LIMIT CASE WHEN page_size BETWEEN 1 AND 50 THEN page_size+1 ELSE 0 END
 )
 SELECT CASE WHEN EXISTS(SELECT 1 FROM origin)
  THEN coalesce((SELECT jsonb_agg(to_jsonb(p) ORDER BY p.id) FROM page p),'[]'::jsonb)
  ELSE NULL END;
$$;
REVOKE ALL ON FUNCTION family.related_result(uuid,uuid,uuid,integer) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION family.related_result(uuid,uuid,uuid,integer)
 TO family_fixture_owner_a,family_fixture_child_a,family_fixture_owner_b;
-- Collaboration history is metadata-only; runtime roles cannot access the table.
CREATE TABLE family.record_changes(
 household_id uuid NOT NULL,record_id uuid NOT NULL,revision bigint NOT NULL CHECK(revision>0),
 actor name NOT NULL,changed_at timestamptz NOT NULL,
 kind text NOT NULL CHECK(kind IN ('created','edited')),
 title_changed boolean NOT NULL,due_changed boolean NOT NULL,
 PRIMARY KEY(household_id,record_id,revision),
 FOREIGN KEY(household_id,record_id) REFERENCES family.records(household_id,id)
);
ALTER TABLE family.record_changes ENABLE ROW LEVEL SECURITY;
REVOKE ALL ON family.record_changes FROM PUBLIC;
CREATE FUNCTION family.capture_change() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER
SET search_path=pg_catalog,family AS $$
BEGIN
 IF TG_OP='INSERT' THEN
  INSERT INTO family.record_changes VALUES(NEW.household_id,NEW.id,NEW.revision,session_user,clock_timestamp(),'created',false,false);
 ELSE
  IF NEW.revision<>OLD.revision+1 THEN RAISE EXCEPTION 'revision step required' USING ERRCODE='23514'; END IF;
  INSERT INTO family.record_changes VALUES(NEW.household_id,NEW.id,NEW.revision,session_user,clock_timestamp(),'edited',
   NEW.title IS DISTINCT FROM OLD.title,NEW.due_at IS DISTINCT FROM OLD.due_at);
 END IF;
 DELETE FROM family.record_changes WHERE household_id=NEW.household_id AND record_id=NEW.id AND revision<=NEW.revision-32;
 RETURN NULL;
END;
$$;
REVOKE ALL ON FUNCTION family.capture_change() FROM PUBLIC;
CREATE TRIGGER capture_record_change AFTER INSERT OR UPDATE ON family.records
 FOR EACH ROW EXECUTE FUNCTION family.capture_change();

-- Both field-presence flags are required; a present NULL date clears it.
CREATE FUNCTION family.patch_record(h uuid,r uuid,expected bigint,has_title boolean,new_title text,has_due boolean,new_due timestamptz)
RETURNS jsonb LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,family AS $$
DECLARE old_row family.records%ROWTYPE; effective_title text; effective_due timestamptz;
BEGIN
 IF current_setting('transaction_isolation')<>'read committed' THEN RAISE EXCEPTION 'read committed required' USING ERRCODE='25000'; END IF;
 IF expected IS NULL OR expected<1 OR has_title IS NULL OR has_due IS NULL OR NOT (has_title OR has_due)
 OR (NOT has_title AND new_title IS NOT NULL) OR (NOT has_due AND new_due IS NOT NULL)
 OR (has_title AND (new_title IS NULL OR octet_length(new_title) NOT BETWEEN 1 AND 240 OR btrim(new_title)='' OR new_title ~ '[[:cntrl:]]'))
 OR (has_due AND new_due IS NOT NULL AND (NOT isfinite(new_due) OR new_due<'1970-01-01 UTC'::timestamptz OR new_due>'9999-12-31 23:59:59 UTC'::timestamptz OR new_due<>date_trunc('second',new_due)))
 THEN RETURN NULL; END IF;
 IF NOT EXISTS(SELECT 1 FROM family.memberships m WHERE m.household_id=h AND m.login=session_user) THEN RETURN NULL; END IF;
 PERFORM 1 FROM family.households WHERE id=h FOR SHARE;
 IF NOT family.can_access(h,r,'read') OR NOT family.can_access(h,r,'write') THEN RETURN NULL; END IF;
 SELECT * INTO old_row FROM family.records WHERE household_id=h AND id=r FOR UPDATE;
 IF NOT FOUND OR NOT family.can_access(h,r,'read') OR NOT family.can_access(h,r,'write') THEN RETURN NULL; END IF;
 IF old_row.revision<>expected THEN RETURN jsonb_build_object('status','conflict','revision',old_row.revision); END IF;
 effective_title:=CASE WHEN has_title THEN new_title ELSE old_row.title END;
 effective_due:=CASE WHEN has_due THEN new_due ELSE old_row.due_at END;
 IF effective_title=old_row.title AND effective_due IS NOT DISTINCT FROM old_row.due_at THEN
  RETURN jsonb_build_object('status','unchanged','revision',old_row.revision);
 END IF;
 IF old_row.revision=9223372036854775807 THEN RETURN NULL; END IF;
 UPDATE family.records SET title=effective_title,due_at=effective_due,revision=expected+1 WHERE household_id=h AND id=r;
 RETURN jsonb_build_object('status','updated','revision',expected+1);
END;
$$;
CREATE FUNCTION family.change_history(h uuid,r uuid)
RETURNS jsonb LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,family AS $$
DECLARE history jsonb; first_revision bigint; current_revision bigint;
BEGIN
 IF current_setting('transaction_isolation')<>'read committed' THEN RETURN NULL; END IF;
 IF NOT EXISTS(SELECT 1 FROM family.memberships m WHERE m.household_id=h AND m.login=session_user) THEN RETURN NULL; END IF;
 PERFORM 1 FROM family.households WHERE id=h FOR SHARE;
 IF NOT family.can_access(h,r,'read') OR NOT family.can_access(h,r,'write') THEN RETURN NULL; END IF;
 SELECT coalesce(jsonb_agg(jsonb_build_object('revision',c.revision,'actor',c.actor,'at',c.changed_at,'kind',c.kind,
 'title_changed',c.title_changed,'due_changed',c.due_changed) ORDER BY c.revision) FILTER (WHERE c.revision IS NOT NULL),'[]'::jsonb),min(c.revision),rec.revision
 INTO history,first_revision,current_revision
 FROM family.records rec LEFT JOIN family.record_changes c ON c.household_id=rec.household_id AND c.record_id=rec.id
 WHERE rec.household_id=h AND rec.id=r GROUP BY rec.revision;
 IF NOT FOUND THEN RETURN NULL; END IF;
 RETURN jsonb_build_object('current_revision',current_revision,'changes',history,'older_changes_omitted',coalesce(first_revision>1,false));
END;
$$;
REVOKE ALL ON FUNCTION family.patch_record(uuid,uuid,bigint,boolean,text,boolean,timestamptz),family.change_history(uuid,uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION family.patch_record(uuid,uuid,bigint,boolean,text,boolean,timestamptz),family.change_history(uuid,uuid)
 TO family_fixture_owner_a,family_fixture_child_a,family_fixture_owner_b;
-- Parenting persistence fixture only. UTC civil days are not timed exchanges.
CREATE TABLE family.parenting_plans(
 household_id uuid NOT NULL, id uuid NOT NULL, child uuid NOT NULL,
 parent_a name NOT NULL REFERENCES family.sharing_accounts(login),
 parent_b name NOT NULL REFERENCES family.sharing_accounts(login),
 anchor date NOT NULL CHECK(anchor BETWEEN DATE '0001-01-01' AND DATE '9999-12-31'),
 pattern text NOT NULL CHECK(pattern ~ '^[AB]{1,56}$'),
 revision bigint NOT NULL DEFAULT 1 CHECK(revision BETWEEN 1 AND 129),
 sequence bigint NOT NULL DEFAULT 0 CHECK(sequence BETWEEN 0 AND 256),
 -- Rises with every decision or participant grant change on this plan. It is
 -- plan-scoped so that it reveals nothing about other children or records.
 authority_version bigint NOT NULL DEFAULT 1 CHECK(authority_version BETWEEN 1 AND 9007199254740991),
 PRIMARY KEY(household_id,id), UNIQUE(household_id,child),
 FOREIGN KEY(household_id,child) REFERENCES family.profiles(household_id,id),
 CHECK(id<>'00000000-0000-0000-0000-000000000000' AND parent_a<>parent_b)
);
CREATE TABLE family.parenting_proposals(
 household_id uuid NOT NULL, plan_id uuid NOT NULL, sequence bigint NOT NULL CHECK(sequence BETWEEN 1 AND 256),
 base_revision bigint NOT NULL CHECK(base_revision BETWEEN 1 AND 129),
 proposer name NOT NULL REFERENCES family.sharing_accounts(login),
 first_day date NOT NULL, last_day date NOT NULL,
 slot text NOT NULL CHECK(slot IN ('A','B')),
 state text NOT NULL DEFAULT 'pending' CHECK(state IN ('pending','accepted','declined','withdrawn','expired','cancelled','superseded')),
 opened_at timestamptz NOT NULL, resolved_at timestamptz, resolver name REFERENCES family.sharing_accounts(login),
 PRIMARY KEY(household_id,plan_id,sequence),
 FOREIGN KEY(household_id,plan_id) REFERENCES family.parenting_plans(household_id,id),
 CHECK(first_day BETWEEN DATE '0001-01-01' AND DATE '9999-12-31' AND last_day BETWEEN first_day AND DATE '9999-12-31'),
 CHECK((state='pending' AND resolved_at IS NULL AND resolver IS NULL)
 OR (state IN ('cancelled','superseded') AND resolved_at IS NOT NULL AND resolver IS NULL)
 OR (state IN ('accepted','declined','withdrawn','expired') AND resolved_at IS NOT NULL AND resolver IS NOT NULL)),
 CHECK(resolved_at IS NULL OR resolved_at>=opened_at)
);
-- One open request for each parent.
CREATE UNIQUE INDEX parenting_one_pending ON family.parenting_proposals(household_id,plan_id,proposer) WHERE state='pending';
ALTER TABLE family.parenting_plans ENABLE ROW LEVEL SECURITY;
ALTER TABLE family.parenting_proposals ENABLE ROW LEVEL SECURITY;
REVOKE ALL ON family.parenting_plans,family.parenting_proposals FROM PUBLIC;
CREATE TRIGGER parenting_plan_lock BEFORE INSERT OR UPDATE OR DELETE ON family.parenting_plans FOR EACH ROW EXECUTE FUNCTION family.lock_household_change();
CREATE TRIGGER parenting_proposal_lock BEFORE INSERT OR UPDATE OR DELETE ON family.parenting_proposals FOR EACH ROW EXECUTE FUNCTION family.lock_household_change();

-- Private direct-grant check, excluding passes and household wildcards.
CREATE FUNCTION family.parenting_direct(h uuid,c uuid,who name,edit boolean,t timestamptz)
RETURNS boolean LANGUAGE sql STABLE SET search_path=pg_catalog,family AS $$
 SELECT family.authority_sound(h) AND EXISTS(SELECT 1 FROM family.memberships m JOIN family.sharing_accounts a USING(login)
 WHERE m.household_id=h AND m.login=who AND a.active)
 AND EXISTS(SELECT 1 FROM family.profiles p WHERE p.household_id=h AND p.id=c)
 AND NOT EXISTS(SELECT 1 FROM (VALUES('read'),('write')) req(action)
 WHERE (req.action='read' OR edit) AND NOT EXISTS(SELECT 1 FROM family.grants g
 WHERE g.household_id=h AND g.scope_id=c AND g.login=who AND g.class='schedule'
 AND g.action=req.action AND NOT g.revoked AND g.authority_epoch=family.current_epoch()
 AND g.starts_at<=t AND t<g.expires_at));
$$;
CREATE FUNCTION family.parenting_can_edit(p family.parenting_plans,t timestamptz)
RETURNS boolean LANGUAGE sql STABLE SET search_path=pg_catalog,family AS $$
 SELECT session_user IN (p.parent_a,p.parent_b) AND family.sharing_fresh(p.household_id,t)
 AND family.parenting_direct(p.household_id,p.child,p.parent_a,true,t)
 AND family.parenting_direct(p.household_id,p.child,p.parent_b,true,t);
$$;
REVOKE ALL ON FUNCTION family.parenting_direct(uuid,uuid,name,boolean,timestamptz),family.parenting_can_edit(family.parenting_plans,timestamptz) FROM PUBLIC;

-- Trusted authority changes permanently cancel affected pending requests.
-- Regrant does not revive them. Reads and agreed history stay independently scoped.
CREATE FUNCTION family.parenting_cancel_on_grant_change()
RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER SET search_path=pg_catalog,family AS $$
BEGIN
 IF OLD.class='schedule' AND OLD.action IN ('read','write') THEN
  UPDATE family.parenting_plans p SET authority_version=p.authority_version+1
  WHERE p.household_id=OLD.household_id AND p.child=OLD.scope_id AND OLD.login IN(p.parent_a,p.parent_b);
  UPDATE family.parenting_proposals q SET state='cancelled',resolved_at=greatest(clock_timestamp(),q.opened_at)
  FROM family.parenting_plans p WHERE q.household_id=p.household_id AND q.plan_id=p.id AND q.state='pending'
  AND p.household_id=OLD.household_id AND p.child=OLD.scope_id AND OLD.login IN(p.parent_a,p.parent_b);
 END IF;
 RETURN NULL;
END;
$$;
REVOKE ALL ON FUNCTION family.parenting_cancel_on_grant_change() FROM PUBLIC;
CREATE TRIGGER parenting_cancel_grant AFTER UPDATE OR DELETE ON family.grants FOR EACH ROW EXECUTE FUNCTION family.parenting_cancel_on_grant_change();

-- A caller-held witness is a precondition: the last epoch and version that the
-- trusted service saw, kept outside this database. It catches a rollback that
-- leaves no trace here, such as a reverted disk snapshot. Both or neither.
CREATE FUNCTION family.parenting_witnessed(p family.parenting_plans,witness_epoch bigint,witness_version bigint)
RETURNS boolean LANGUAGE sql STABLE SET search_path=pg_catalog,family AS $$
 SELECT CASE WHEN witness_epoch IS NULL AND witness_version IS NULL THEN true
 ELSE coalesce(witness_epoch=family.current_epoch() AND p.authority_version>=witness_version,false) END;
$$;
REVOKE ALL ON FUNCTION family.parenting_witnessed(family.parenting_plans,bigint,bigint) FROM PUBLIC;

-- A single household exclusive lock serializes proposal decisions and grant changes.
-- Trusted fixture enrollment is a private table insert, not a runtime API.
CREATE FUNCTION family.parenting_propose(h uuid,pid uuid,expected bigint,request_first date,request_last date,request_slot text,
 witness_epoch bigint DEFAULT NULL,witness_version bigint DEFAULT NULL)
RETURNS bigint LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,family AS $$
DECLARE p family.parenting_plans%ROWTYPE; t timestamptz; today date;
BEGIN
 IF current_setting('transaction_isolation')<>'read committed' OR expected IS NULL OR request_first IS NULL OR request_last IS NULL OR request_slot IS NULL
 OR request_slot NOT IN ('A','B') OR NOT isfinite(request_first) OR NOT isfinite(request_last) OR request_last<request_first OR request_last>DATE '9999-12-31' THEN RETURN NULL; END IF;
 IF NOT EXISTS(SELECT 1 FROM family.memberships m WHERE m.household_id=h AND m.login=session_user) THEN RETURN NULL; END IF;
 PERFORM 1 FROM family.households WHERE id=h FOR UPDATE;
 SELECT * INTO p FROM family.parenting_plans WHERE household_id=h AND id=pid;
 IF NOT FOUND THEN RETURN NULL; END IF;
 t:=family.advance_clock(h); today:=(t AT TIME ZONE 'UTC')::date;
 IF t IS NULL OR NOT family.parenting_witnessed(p,witness_epoch,witness_version) OR NOT family.parenting_can_edit(p,t) OR p.revision<>expected OR p.sequence>=256 OR p.revision>=129
 OR request_first<=today OR request_first<p.anchor THEN RETURN NULL; END IF;
 IF EXISTS(SELECT 1 FROM family.parenting_proposals q WHERE q.household_id=h AND q.plan_id=pid
 AND ((q.state='pending' AND q.proposer=session_user) OR (q.state='accepted' AND q.first_day<=request_last AND q.last_day>=request_first))) THEN RETURN NULL; END IF;
 UPDATE family.parenting_plans SET sequence=p.sequence+1,authority_version=p.authority_version+1 WHERE household_id=h AND id=pid;
 INSERT INTO family.parenting_proposals(household_id,plan_id,sequence,base_revision,proposer,first_day,last_day,slot,opened_at)
 VALUES(h,pid,p.sequence+1,p.revision,session_user,request_first,request_last,request_slot,t);
 RETURN p.sequence+1;
END;
$$;
CREATE FUNCTION family.parenting_resolve(h uuid,pid uuid,expected bigint,seq bigint,decision text,
 witness_epoch bigint DEFAULT NULL,witness_version bigint DEFAULT NULL)
RETURNS bigint LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,family AS $$
DECLARE p family.parenting_plans%ROWTYPE; q family.parenting_proposals%ROWTYPE; t timestamptz; today date;
BEGIN
 IF current_setting('transaction_isolation')<>'read committed' OR expected IS NULL OR seq IS NULL OR decision IS NULL
 OR decision NOT IN ('accepted','declined','withdrawn','expired') THEN RETURN NULL; END IF;
 IF NOT EXISTS(SELECT 1 FROM family.memberships m WHERE m.household_id=h AND m.login=session_user) THEN RETURN NULL; END IF;
 PERFORM 1 FROM family.households WHERE id=h FOR UPDATE;
 SELECT * INTO p FROM family.parenting_plans WHERE household_id=h AND id=pid;
 IF NOT FOUND THEN RETURN NULL; END IF;
 t:=family.advance_clock(h); today:=(t AT TIME ZONE 'UTC')::date;
 IF t IS NULL OR NOT family.parenting_witnessed(p,witness_epoch,witness_version) OR NOT family.parenting_can_edit(p,t) OR p.revision<>expected THEN RETURN NULL; END IF;
 SELECT * INTO q FROM family.parenting_proposals WHERE household_id=h AND plan_id=pid AND sequence=seq AND state='pending';
 IF NOT FOUND OR q.base_revision<>expected OR t<q.opened_at
 OR (decision='expired' AND today<q.first_day)
 OR (decision<>'expired' AND today>=q.first_day)
 OR (decision IN ('accepted','declined') AND q.proposer=session_user)
 OR (decision='withdrawn' AND q.proposer<>session_user) THEN RETURN NULL; END IF;
 UPDATE family.parenting_proposals SET state=decision,resolved_at=t,resolver=session_user
 WHERE household_id=h AND plan_id=pid AND sequence=seq;
 -- After a yes, the other parent's open request ends if both are for some of the
 -- same days, or if the plan has no room left. Otherwise it moves to the new
 -- revision, so that an answer prepared for the older plan is refused.
 IF decision='accepted' THEN
  UPDATE family.parenting_proposals o SET state='superseded',resolved_at=t WHERE o.household_id=h AND o.plan_id=pid
  AND o.state='pending' AND ((o.first_day<=q.last_day AND o.last_day>=q.first_day) OR p.revision>=128);
  UPDATE family.parenting_proposals o SET base_revision=p.revision+1 WHERE o.household_id=h AND o.plan_id=pid AND o.state='pending';
 END IF;
 UPDATE family.parenting_plans SET revision=p.revision+CASE WHEN decision='accepted' THEN 1 ELSE 0 END,
 authority_version=p.authority_version+1 WHERE household_id=h AND id=pid;
 RETURN p.revision+CASE WHEN decision='accepted' THEN 1 ELSE 0 END;
END;
$$;

-- Bounded calendar projection and the newest request of each parent, newest
-- first, in one authorized statement.
CREATE FUNCTION family.parenting_view(h uuid,pid uuid,request_first date,request_last date)
RETURNS jsonb LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,family AS $$
DECLARE p family.parenting_plans%ROWTYPE; t timestamptz; days jsonb; requests jsonb;
BEGIN
 IF current_setting('transaction_isolation')<>'read committed' OR request_first IS NULL OR request_last IS NULL
 OR NOT isfinite(request_first) OR NOT isfinite(request_last) OR request_first<DATE '0001-01-01'
 OR request_first>DATE '9999-12-31' OR request_last<DATE '0001-01-01'
 OR request_last>DATE '9999-12-31' THEN RETURN NULL; END IF;
 IF request_last-request_first NOT BETWEEN 0 AND 365 THEN RETURN NULL; END IF;
 IF NOT EXISTS(SELECT 1 FROM family.memberships m WHERE m.household_id=h AND m.login=session_user) THEN RETURN NULL; END IF;
 PERFORM 1 FROM family.households WHERE id=h FOR SHARE;
 SELECT * INTO p FROM family.parenting_plans WHERE household_id=h AND id=pid;
 t:=clock_timestamp();
 IF NOT FOUND OR session_user NOT IN(p.parent_a,p.parent_b)
 OR NOT family.parenting_direct(h,p.child,session_user,false,t) OR request_first<p.anchor THEN RETURN NULL; END IF;
 -- Include the preceding day only when it exists in the agreed plan.
 -- Compute change markers before removing it from the requested window.
 WITH assignments AS (
  SELECT n,request_first+n AS day,
   coalesce(q.slot,substr(p.pattern,mod(request_first+n-p.anchor,length(p.pattern))+1,1)) AS care_slot,
   q.sequence IS NOT NULL AS is_exception
  FROM generate_series(CASE WHEN request_first>p.anchor THEN -1 ELSE 0 END,request_last-request_first) n
  LEFT JOIN family.parenting_proposals q ON q.household_id=h AND q.plan_id=pid AND q.state='accepted'
   AND request_first+n BETWEEN q.first_day AND q.last_day
 ), marked AS (
  SELECT *,coalesce(care_slot<>lag(care_slot) OVER(ORDER BY n),false) AS assignment_changed FROM assignments
 )
 SELECT jsonb_agg(jsonb_build_object('day',day,'slot',care_slot,'exception',is_exception,
 'assignment_changed',assignment_changed) ORDER BY n) INTO days FROM marked WHERE n>=0;
 SELECT coalesce(jsonb_agg(jsonb_build_object('sequence',q.sequence,'base_revision',q.base_revision,'state',q.state,'first_day',q.first_day,'last_day',q.last_day,'slot',q.slot,
 'proposer',CASE WHEN q.proposer=p.parent_a THEN 'A' ELSE 'B' END) ORDER BY q.sequence DESC),'[]') INTO requests
 FROM (SELECT DISTINCT ON (x.proposer) x.* FROM family.parenting_proposals x WHERE x.household_id=h AND x.plan_id=pid
  ORDER BY x.proposer,x.sequence DESC) q;
 RETURN jsonb_build_object('household',p.household_id,'child',p.child,'plan',p.id,'epoch',family.current_epoch(),'authority_version',p.authority_version,'revision',p.revision,'days',days,'requests',requests);
END;
$$;
REVOKE ALL ON FUNCTION family.parenting_propose(uuid,uuid,bigint,date,date,text,bigint,bigint),family.parenting_resolve(uuid,uuid,bigint,bigint,text,bigint,bigint),family.parenting_view(uuid,uuid,date,date) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION family.parenting_propose(uuid,uuid,bigint,date,date,text,bigint,bigint),family.parenting_resolve(uuid,uuid,bigint,bigint,text,bigint,bigint),family.parenting_view(uuid,uuid,date,date)
 TO family_fixture_owner_a,family_fixture_child_a,family_fixture_owner_b;
-- Terminal receipt lookup for uncertain writes; does not replay a mutation.
CREATE FUNCTION family.parenting_receipt(h uuid,pid uuid,seq bigint)
RETURNS jsonb LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,family AS $$
DECLARE p family.parenting_plans%ROWTYPE; t timestamptz; result jsonb;
BEGIN
 IF current_setting('transaction_isolation')<>'read committed' OR seq IS NULL OR seq NOT BETWEEN 1 AND 256 THEN RETURN NULL; END IF;
 IF NOT EXISTS(SELECT 1 FROM family.memberships m WHERE m.household_id=h AND m.login=session_user) THEN RETURN NULL; END IF;
 PERFORM 1 FROM family.households WHERE id=h FOR SHARE;
 SELECT * INTO p FROM family.parenting_plans WHERE household_id=h AND id=pid;
 t:=clock_timestamp();
 IF NOT FOUND OR session_user NOT IN(p.parent_a,p.parent_b)
 OR NOT family.parenting_direct(h,p.child,session_user,false,t) THEN RETURN NULL; END IF;
 SELECT jsonb_build_object('household',h,'child',p.child,'plan',pid,'epoch',family.current_epoch(),'authority_version',p.authority_version,'sequence',q.sequence,
 'base_revision',q.base_revision,'agreed_revision',q.base_revision+CASE WHEN q.state='accepted' THEN 1 ELSE 0 END,
 'state',q.state,'proposer',CASE WHEN q.proposer=p.parent_a THEN 'A' ELSE 'B' END,
 'resolver',CASE WHEN q.resolver=p.parent_a THEN 'A' WHEN q.resolver=p.parent_b THEN 'B' ELSE NULL END,
 'resolved_at',q.resolved_at) INTO result
 FROM family.parenting_proposals q WHERE q.household_id=h AND q.plan_id=pid AND q.sequence=seq AND q.state<>'pending';
 RETURN result;
END;
$$;
REVOKE ALL ON FUNCTION family.parenting_receipt(uuid,uuid,bigint) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION family.parenting_receipt(uuid,uuid,bigint)
 TO family_fixture_owner_a,family_fixture_child_a,family_fixture_owner_b;

-- Trusted operator functions. No runtime role may execute them.
-- Start a new authority epoch after a restore, copy, promotion or clock repair.
-- floor_epoch and floor_time come from the witness kept outside this database,
-- so a new epoch can neither repeat an older one nor start in the past.
-- Everything that a revocation might have ended since the backup is withdrawn:
-- pending requests, passes, designated administrators and recent verification.
-- Grants stay recorded but are inert until authority confirms them again.
CREATE FUNCTION family.begin_epoch(floor_epoch bigint,floor_time timestamptz)
RETURNS bigint LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,family AS $$
DECLARE t timestamptz; next_epoch bigint;
BEGIN
 IF current_setting('transaction_isolation')<>'read committed' THEN RAISE EXCEPTION 'read committed required' USING ERRCODE='25000'; END IF;
 IF floor_epoch IS NULL OR floor_epoch<1 OR floor_time IS NULL OR NOT isfinite(floor_time) THEN
  RAISE EXCEPTION 'witness required' USING ERRCODE='22023';
 END IF;
 PERFORM 1 FROM family.households ORDER BY id FOR UPDATE;
 PERFORM 1 FROM family.lineage FOR UPDATE;
 t:=clock_timestamp();
 IF t<floor_time THEN RAISE EXCEPTION 'server clock is behind the witness' USING ERRCODE='22023'; END IF;
 UPDATE family.parenting_proposals SET state='cancelled',resolved_at=greatest(t,opened_at) WHERE state='pending';
 UPDATE family.sharing_passes SET state='revoked',revision=revision+1,changed_at=greatest(t,changed_at) WHERE state IN ('pending','accepted');
 DELETE FROM family.sharing_step_up;
 DELETE FROM family.sharing_admins;
 UPDATE family.parenting_plans SET authority_version=authority_version+1;
 UPDATE family.households SET observed_at=t;
 UPDATE family.lineage l SET epoch=greatest(l.epoch,floor_epoch)+1,system_identifier=s.system_identifier,
 database_oid=s.database_oid,timeline=s.timeline,started_at=t,beat_at=t FROM family.server_lineage() s RETURNING l.epoch INTO next_epoch;
 RETURN next_epoch;
END;
$$;
-- Confirm one account's unrevoked grants in the current epoch, after checking
-- them against the authoritative source. Returns how many were confirmed.
CREATE FUNCTION family.confirm_grants(h uuid,who name)
RETURNS bigint LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,family AS $$
DECLARE confirmed bigint;
BEGIN
 PERFORM 1 FROM family.households WHERE id=h FOR UPDATE;
 IF NOT family.authority_sound(h) THEN RAISE EXCEPTION 'start a new epoch first' USING ERRCODE='55000'; END IF;
 UPDATE family.grants SET authority_epoch=family.current_epoch() WHERE household_id=h AND login=who AND NOT revoked
 AND authority_epoch<>family.current_epoch();
 GET DIAGNOSTICS confirmed=ROW_COUNT;
 RETURN confirmed;
END;
$$;
-- Heartbeat for a trusted scheduler. Expiry that passes while nobody changes
-- anything is remembered only when the clock is observed. False means trouble.
CREATE FUNCTION family.observe_clock() RETURNS boolean LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,family AS $$
DECLARE t timestamptz;
BEGIN
 IF NOT family.lineage_current() THEN RETURN false; END IF;
 PERFORM 1 FROM family.households ORDER BY id FOR UPDATE;
 t:=clock_timestamp();
 IF EXISTS(SELECT 1 FROM family.households WHERE observed_at>t) THEN RETURN false; END IF;
 UPDATE family.households SET observed_at=t;
 RETURN true;
END;
$$;
-- The same heartbeat, compared with what the witness store outside this database
-- remembers: the highest epoch and the time of the last beat, in microseconds
-- since 1970. Every household is covered, records included. A database that lost
-- a remembered beat was set back in place. Nothing is changed unless it is sound.
CREATE FUNCTION family.heartbeat(witness_epoch bigint,witness_micros bigint,OUT verdict text,OUT beat_epoch bigint,OUT beat_micros bigint)
LANGUAGE plpgsql VOLATILE SECURITY DEFINER SET search_path=pg_catalog,family AS $$
DECLARE l family.lineage; seen timestamptz; t timestamptz;
BEGIN
 IF current_setting('transaction_isolation')<>'read committed' THEN RAISE EXCEPTION 'read committed required' USING ERRCODE='25000'; END IF;
 IF witness_epoch IS NULL OR witness_epoch<1 OR witness_micros IS NULL OR witness_micros NOT BETWEEN 0 AND 9007199254740991 THEN
  RAISE EXCEPTION 'witness required' USING ERRCODE='22023';
 END IF;
 seen:=timestamptz 'epoch'+witness_micros*interval '1 microsecond';
 PERFORM 1 FROM family.households ORDER BY id FOR UPDATE;
 SELECT * INTO STRICT l FROM family.lineage FOR UPDATE;
 IF NOT family.lineage_current() THEN verdict:='lineage'; RETURN; END IF;
 IF l.epoch<witness_epoch OR l.beat_at<seen THEN verdict:='rolled_back'; RETURN; END IF;
 IF clock_timestamp()<l.beat_at OR NOT family.observe_clock() THEN verdict:='clock'; RETURN; END IF;
 t:=clock_timestamp();
 UPDATE family.lineage SET beat_at=t WHERE beat_at<=t;
 IF NOT FOUND THEN verdict:='clock'; RETURN; END IF;
 verdict:='sound'; beat_epoch:=l.epoch; beat_micros:=(extract(epoch FROM t)*1000000)::bigint;
END;
$$;
REVOKE ALL ON FUNCTION family.begin_epoch(bigint,timestamptz),family.confirm_grants(uuid,name),family.observe_clock(),family.heartbeat(bigint,bigint) FROM PUBLIC;
-- The heartbeat login can do nothing else: no table, no other function.
GRANT USAGE ON SCHEMA family TO family_fixture_clock;
GRANT EXECUTE ON FUNCTION family.heartbeat(bigint,bigint) TO family_fixture_clock;
COMMIT;
