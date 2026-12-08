-- Synthetic PostgreSQL contract. Apply only to a disposable empty database.
BEGIN;
SET LOCAL ROLE family_fixture_schema_owner;
CREATE SCHEMA family;
REVOKE CREATE ON SCHEMA public FROM PUBLIC;
REVOKE ALL ON SCHEMA family FROM PUBLIC;
CREATE TABLE family.households(id uuid PRIMARY KEY);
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
 record_class:=CASE WHEN new_kind='task' THEN 'task' WHEN new_kind='note' THEN 'note' ELSE 'schedule' END;
 scopes:=CASE WHEN new_scope='household' THEN ARRAY[zero_id] ELSE children END;
 IF EXISTS(SELECT 1 FROM unnest(children) x WHERE NOT EXISTS(SELECT 1 FROM family.profiles p WHERE p.household_id=h AND p.id=x))
 OR EXISTS(SELECT 1 FROM unnest(scopes) x CROSS JOIN (VALUES ('read'),('write')) required(action)
 WHERE NOT EXISTS(SELECT 1 FROM family.grants g WHERE g.household_id=h AND g.login=session_user AND g.scope_id=x
 AND g.class=record_class AND g.action=required.action AND NOT g.revoked
 AND g.starts_at<=clock_timestamp() AND clock_timestamp()<g.expires_at))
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
COMMIT;
