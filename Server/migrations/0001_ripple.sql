-- PostgreSQL 15+. Apply in a single transaction and restrict schema access to the service.
CREATE SCHEMA ripple;
REVOKE ALL ON SCHEMA ripple FROM PUBLIC;

CREATE DOMAIN ripple.uuid_v4 AS uuid
  CHECK (substr(VALUE::text, 15, 1) = '4' AND substr(VALUE::text, 20, 1) IN ('8', '9', 'a', 'b'));

-- Look up emails by a keyed digest. Never store plaintext codes or tokens.
CREATE TABLE ripple.accounts (
  user_id integer GENERATED ALWAYS AS IDENTITY PRIMARY KEY CHECK (user_id > 0),
  email_lookup bytea NOT NULL UNIQUE CHECK (octet_length(email_lookup) = 32),
  email_ciphertext bytea NOT NULL CHECK (octet_length(email_ciphertext) > 0),
  profile_ciphertext bytea NOT NULL CHECK (octet_length(profile_ciphertext) > 0),
  revision bigint NOT NULL DEFAULT 1 CHECK (revision > 0),
  created_at timestamptz NOT NULL DEFAULT clock_timestamp()
);

CREATE TABLE ripple.email_challenges (
  email_lookup bytea PRIMARY KEY CHECK (octet_length(email_lookup) = 32),
  challenge_id ripple.uuid_v4 NOT NULL UNIQUE,
  verifier bytea NOT NULL CHECK (octet_length(verifier) > 0),
  failed_attempts integer NOT NULL DEFAULT 0 CHECK (failed_attempts >= 0),
  issued_at timestamptz NOT NULL DEFAULT clock_timestamp(),
  expires_at timestamptz NOT NULL CHECK (expires_at > issued_at)
);

CREATE TABLE ripple.sessions (
  user_id integer NOT NULL REFERENCES ripple.accounts,
  platform smallint NOT NULL CHECK (platform IN (1, 2)),
  device_id ripple.uuid_v4 NOT NULL,
  session_id ripple.uuid_v4 NOT NULL UNIQUE,
  access_verifier bytea NOT NULL UNIQUE CHECK (octet_length(access_verifier) > 0),
  refresh_verifier bytea NOT NULL UNIQUE CHECK (octet_length(refresh_verifier) > 0),
  issued_at timestamptz NOT NULL DEFAULT clock_timestamp(),
  access_expires_at timestamptz NOT NULL CHECK (access_expires_at > issued_at),
  refresh_expires_at timestamptz NOT NULL CHECK (refresh_expires_at >= access_expires_at),
  PRIMARY KEY (user_id, platform)
);

-- Cache only the minimum result needed for retries. Exclude message bodies and tokens.
CREATE TABLE ripple.operations (
  user_id integer NOT NULL REFERENCES ripple.accounts,
  operation_id ripple.uuid_v4 NOT NULL,
  method text NOT NULL CHECK (method <> ''),
  request_digest bytea NOT NULL CHECK (octet_length(request_digest) = 32),
  result_ciphertext bytea NOT NULL,
  created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
  PRIMARY KEY (user_id, operation_id)
);

CREATE TABLE ripple.contact_requests (
  application_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  applicant_id integer NOT NULL REFERENCES ripple.accounts,
  target_id integer NOT NULL REFERENCES ripple.accounts CHECK (target_id <> applicant_id),
  decision boolean,
  created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
  decided_at timestamptz,
  removed_at timestamptz CHECK (removed_at IS NULL OR decision IS TRUE),
  CHECK ((decision IS NULL) = (decided_at IS NULL))
);
CREATE UNIQUE INDEX contact_live ON ripple.contact_requests
  (least(applicant_id, target_id), greatest(applicant_id, target_id)) WHERE decision IS NOT FALSE AND removed_at IS NULL;
CREATE INDEX contact_inbox ON ripple.contact_requests (target_id, application_id DESC);
CREATE INDEX contact_outbox ON ripple.contact_requests (applicant_id, application_id DESC);

CREATE TABLE ripple.groups (
  group_id integer GENERATED ALWAYS AS IDENTITY PRIMARY KEY CHECK (group_id > 0),
  owner_id integer NOT NULL REFERENCES ripple.accounts,
  profile_ciphertext bytea NOT NULL CHECK (octet_length(profile_ciphertext) > 0),
  approval_required boolean NOT NULL DEFAULT true,
  revision bigint NOT NULL DEFAULT 1 CHECK (revision > 0),
  created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
  dissolved_at timestamptz
);

CREATE TABLE ripple.group_requests (
  application_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  group_id integer NOT NULL REFERENCES ripple.groups,
  applicant_id integer NOT NULL REFERENCES ripple.accounts,
  decision boolean,
  reviewer_id integer REFERENCES ripple.accounts,
  created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
  decided_at timestamptz,
  CHECK ((decision IS NULL) = (decided_at IS NULL)),
  CHECK ((decision IS NULL AND reviewer_id IS NULL) OR decision IS TRUE OR (decision IS FALSE AND reviewer_id IS NOT NULL))
);
CREATE UNIQUE INDEX group_pending ON ripple.group_requests (group_id, applicant_id) WHERE decision IS NULL;
CREATE INDEX group_inbox ON ripple.group_requests (group_id, application_id DESC);

-- Widen both IDs before packing the larger ID into the upper 32 bits.
CREATE TABLE ripple.conversations (
  conversation_id bigint PRIMARY KEY CHECK (conversation_id > 0),
  group_id integer UNIQUE REFERENCES ripple.groups,
  low_id integer REFERENCES ripple.accounts,
  high_id integer REFERENCES ripple.accounts,
  last_message_id bigint NOT NULL DEFAULT 0 CHECK (last_message_id >= 0),
  CHECK (
    (group_id IS NOT NULL AND low_id IS NULL AND high_id IS NULL AND conversation_id = group_id::bigint)
    OR
    (group_id IS NULL AND low_id IS NOT NULL AND high_id IS NOT NULL AND high_id > low_id
      AND conversation_id = ((high_id::bigint << 32) | low_id::bigint))
  )
);

-- A membership covers [first_message_id, end_message_id). An empty interval is valid.
CREATE TABLE ripple.group_memberships (
  membership_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  group_id integer NOT NULL REFERENCES ripple.conversations (group_id),
  user_id integer NOT NULL REFERENCES ripple.accounts,
  first_message_id bigint NOT NULL CHECK (first_message_id > 0),
  end_message_id bigint CHECK (end_message_id >= first_message_id),
  joined_at timestamptz NOT NULL DEFAULT clock_timestamp(),
  left_at timestamptz,
  CHECK ((left_at IS NULL) = (end_message_id IS NULL))
);
CREATE UNIQUE INDEX active_group_member ON ripple.group_memberships (group_id, user_id) WHERE end_message_id IS NULL;
CREATE INDEX memberships_by_user ON ripple.group_memberships (user_id, group_id, first_message_id);

-- Join, leave and send lock the same conversation row to serialize membership boundaries.
CREATE FUNCTION ripple.guard_membership() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, ripple, pg_temp AS $$
DECLARE
  v_boundary bigint;
BEGIN
  SELECT last_message_id + 1 INTO STRICT v_boundary FROM conversations WHERE group_id = NEW.group_id FOR UPDATE;
  IF TG_OP = 'INSERT' THEN
    IF NEW.left_at IS NOT NULL OR NEW.end_message_id IS NOT NULL OR
       EXISTS (SELECT 1 FROM groups WHERE group_id = NEW.group_id AND dissolved_at IS NOT NULL) THEN
      RAISE EXCEPTION 'invalid membership start' USING ERRCODE = '23514';
    END IF;
    NEW.first_message_id := v_boundary;
  ELSE
    IF OLD.left_at IS NOT NULL OR NEW.left_at IS NULL OR
       (NEW.user_id, NEW.group_id, NEW.first_message_id, NEW.joined_at)
       IS DISTINCT FROM (OLD.user_id, OLD.group_id, OLD.first_message_id, OLD.joined_at) THEN
      RAISE EXCEPTION 'invalid membership end' USING ERRCODE = '23514';
    END IF;
    NEW.end_message_id := v_boundary;
  END IF;
  RETURN NEW;
END;
$$;
CREATE TRIGGER guard_membership BEFORE INSERT OR UPDATE ON ripple.group_memberships
  FOR EACH ROW EXECUTE FUNCTION ripple.guard_membership();

CREATE TABLE ripple.conversation_settings (
  user_id integer NOT NULL REFERENCES ripple.accounts,
  conversation_id bigint NOT NULL REFERENCES ripple.conversations,
  muted boolean NOT NULL DEFAULT false,
  updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
  PRIMARY KEY (user_id, conversation_id)
);

-- Encrypt display metadata. Derive storage keys from random IDs instead of file names.
CREATE TABLE ripple.uploads (
  upload_id ripple.uuid_v4 PRIMARY KEY,
  owner_id integer NOT NULL REFERENCES ripple.accounts,
  purpose smallint NOT NULL CHECK (purpose IN (1, 2, 3)),
  metadata_ciphertext bytea NOT NULL,
  size_bytes bigint NOT NULL CHECK (size_bytes >= 0),
  sha256 bytea NOT NULL CHECK (octet_length(sha256) = 32),
  received_bytes bigint NOT NULL DEFAULT 0 CHECK (received_bytes BETWEEN 0 AND size_bytes),
  created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
  CHECK (received_bytes = size_bytes OR received_bytes % 65536 = 0)
);

CREATE TABLE ripple.files (
  file_id ripple.uuid_v4 PRIMARY KEY,
  upload_id ripple.uuid_v4 NOT NULL UNIQUE REFERENCES ripple.uploads,
  committed_at timestamptz NOT NULL DEFAULT clock_timestamp()
);

ALTER TABLE ripple.accounts ADD COLUMN avatar_file_id ripple.uuid_v4 REFERENCES ripple.files;
ALTER TABLE ripple.groups ADD COLUMN avatar_file_id ripple.uuid_v4 REFERENCES ripple.files;

CREATE FUNCTION ripple.guard_upload() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, ripple, pg_temp AS $$
BEGIN
  IF (TG_OP = 'INSERT' AND NEW.received_bytes <> 0) OR (TG_OP = 'UPDATE' AND (
     NEW.received_bytes < OLD.received_bytes
     OR NEW.received_bytes - OLD.received_bytes > 65536
     OR (NEW.upload_id, NEW.owner_id, NEW.purpose, NEW.metadata_ciphertext, NEW.size_bytes, NEW.sha256)
        IS DISTINCT FROM (OLD.upload_id, OLD.owner_id, OLD.purpose, OLD.metadata_ciphertext, OLD.size_bytes, OLD.sha256))) THEN
    RAISE EXCEPTION 'invalid upload change' USING ERRCODE = '23514';
  END IF;
  RETURN NEW;
END;
$$;
CREATE TRIGGER guard_upload BEFORE INSERT OR UPDATE ON ripple.uploads FOR EACH ROW EXECUTE FUNCTION ripple.guard_upload();

CREATE FUNCTION ripple.guard_file() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, ripple, pg_temp AS $$
BEGIN
  IF TG_OP = 'UPDATE' OR NOT EXISTS (
    SELECT 1 FROM uploads WHERE upload_id = NEW.upload_id AND received_bytes = size_bytes
  ) THEN
    RAISE EXCEPTION 'invalid file commit' USING ERRCODE = '23514';
  END IF;
  RETURN NEW;
END;
$$;
CREATE TRIGGER guard_file BEFORE INSERT OR UPDATE ON ripple.files FOR EACH ROW EXECUTE FUNCTION ripple.guard_file();

CREATE TABLE ripple.messages (
  conversation_id bigint NOT NULL REFERENCES ripple.conversations,
  message_id bigint NOT NULL CHECK (message_id > 0),
  sender_id integer NOT NULL REFERENCES ripple.accounts,
  client_message_id ripple.uuid_v4 NOT NULL,
  request_digest bytea NOT NULL CHECK (octet_length(request_digest) = 32),
  kind smallint NOT NULL CHECK (kind BETWEEN 1 AND 6),
  body_ciphertext bytea NOT NULL CHECK (octet_length(body_ciphertext) > 0),
  file_id ripple.uuid_v4 REFERENCES ripple.files,
  thumbnail_file_id ripple.uuid_v4 REFERENCES ripple.files,
  call_id ripple.uuid_v4 UNIQUE,
  sent_at timestamptz NOT NULL DEFAULT clock_timestamp(),
  PRIMARY KEY (conversation_id, message_id),
  UNIQUE (sender_id, client_message_id),
  CHECK ((kind IN (2, 3, 4)) = (file_id IS NOT NULL)),
  CHECK (thumbnail_file_id IS NULL OR (kind = 2 AND thumbnail_file_id <> file_id)),
  CHECK ((kind = 6) = (call_id IS NOT NULL))
);
CREATE INDEX messages_by_file ON ripple.messages (file_id) WHERE file_id IS NOT NULL;
CREATE INDEX messages_by_thumbnail ON ripple.messages (thumbnail_file_id) WHERE thumbnail_file_id IS NOT NULL;

-- Freeze the audience at send time. Each participant references the same stored body.
CREATE TABLE ripple.message_copies (
  user_id integer NOT NULL REFERENCES ripple.accounts,
  conversation_id bigint NOT NULL,
  message_id bigint NOT NULL,
  delivered_at timestamptz,
  read_at timestamptz,
  deleted_at timestamptz,
  PRIMARY KEY (user_id, conversation_id, message_id),
  FOREIGN KEY (conversation_id, message_id) REFERENCES ripple.messages,
  CHECK (read_at IS NULL OR (delivered_at IS NOT NULL AND read_at >= delivered_at))
);
CREATE INDEX copies_by_message ON ripple.message_copies (conversation_id, message_id, user_id);
CREATE INDEX copies_visible ON ripple.message_copies (user_id, conversation_id, message_id DESC) WHERE deleted_at IS NULL;

-- Per-account row locks serialize sequence allocation and return unused numbers on rollback.
CREATE TABLE ripple.sync_heads (
  user_id integer PRIMARY KEY REFERENCES ripple.accounts,
  last_seq bigint NOT NULL CHECK (last_seq > 0)
);

CREATE TABLE ripple.sync_events (
  user_id integer NOT NULL REFERENCES ripple.accounts,
  sync_seq bigint NOT NULL CHECK (sync_seq > 0),
  kind smallint NOT NULL CHECK (kind BETWEEN 1 AND 7),
  conversation_id bigint,
  message_id bigint,
  recipient_id integer,
  payload_ciphertext bytea,
  created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
  PRIMARY KEY (user_id, sync_seq),
  FOREIGN KEY (user_id, conversation_id, message_id) REFERENCES ripple.message_copies,
  FOREIGN KEY (recipient_id, conversation_id, message_id) REFERENCES ripple.message_copies,
  CHECK (
    (kind IN (1, 2, 3) AND conversation_id IS NOT NULL AND message_id IS NOT NULL AND payload_ciphertext IS NULL)
    OR (kind IN (4, 5, 6, 7) AND conversation_id IS NULL AND message_id IS NULL AND payload_ciphertext IS NOT NULL)
  ),
  CHECK ((kind = 2) = (recipient_id IS NOT NULL))
);

-- Write events in the business transaction, locking affected accounts in ascending user ID order.
CREATE FUNCTION ripple.append_event(
  p_user integer, p_kind integer, p_conversation bigint DEFAULT NULL, p_message bigint DEFAULT NULL,
  p_recipient integer DEFAULT NULL, p_payload bytea DEFAULT NULL
) RETURNS bigint
LANGUAGE plpgsql SET search_path = pg_catalog, ripple, pg_temp AS $$
DECLARE
  v_seq bigint;
BEGIN
  INSERT INTO sync_heads (user_id, last_seq) VALUES (p_user, 1)
  ON CONFLICT (user_id) DO UPDATE SET last_seq = sync_heads.last_seq + 1
  RETURNING last_seq INTO v_seq;
  INSERT INTO sync_events (user_id, sync_seq, kind, conversation_id, message_id, recipient_id, payload_ciphertext)
  VALUES (p_user, v_seq, p_kind, p_conversation, p_message, p_recipient, p_payload);
  RETURN v_seq;
END;
$$;

-- Retries return only the original acknowledgment, even if the sender has deleted their copy.
CREATE FUNCTION ripple.send_message(
  p_sender integer, p_conversation bigint, p_client_id uuid, p_digest bytea,
  p_kind integer, p_body bytea, p_file uuid DEFAULT NULL, p_thumbnail uuid DEFAULT NULL, p_call uuid DEFAULT NULL
) RETURNS TABLE (message_id bigint, sent_at timestamptz)
LANGUAGE plpgsql SET search_path = pg_catalog, ripple, pg_temp AS $$
DECLARE
  v_chat conversations%ROWTYPE;
  v_prior record;
  v_audience integer[];
  v_user integer;
  v_file uuid;
  v_next bigint;
  v_sent timestamptz;
BEGIN
  -- Lock the deduplication key first because concurrent retries may target different conversations.
  PERFORM pg_advisory_xact_lock(hashtextextended(p_sender::text || '/' || p_client_id::text, 0));
  SELECT m.conversation_id, m.message_id, m.sent_at, m.request_digest INTO v_prior
    FROM messages m WHERE m.sender_id = p_sender AND m.client_message_id = p_client_id;
  IF FOUND THEN
    IF v_prior.conversation_id IS DISTINCT FROM p_conversation OR v_prior.request_digest IS DISTINCT FROM p_digest THEN
      RAISE EXCEPTION 'IDEMPOTENCY_MISMATCH';
    END IF;
    RETURN QUERY SELECT v_prior.message_id, v_prior.sent_at;
    RETURN;
  END IF;

  SELECT * INTO v_chat FROM conversations WHERE conversation_id = p_conversation FOR UPDATE;
  IF NOT FOUND THEN
    RAISE EXCEPTION 'NOT_FOUND';
  END IF;
  v_next := v_chat.last_message_id + 1;
  IF v_chat.group_id IS NULL THEN
    v_audience := ARRAY[v_chat.low_id, v_chat.high_id];
    IF NOT (p_sender = ANY(v_audience)) THEN
      RAISE EXCEPTION 'PERMISSION_DENIED';
    END IF;
    PERFORM 1 FROM contact_requests
      WHERE least(applicant_id, target_id) = v_chat.low_id AND greatest(applicant_id, target_id) = v_chat.high_id
        AND decision IS TRUE AND removed_at IS NULL FOR SHARE;
    IF NOT FOUND THEN
      RAISE EXCEPTION 'NOT_CONTACT';
    END IF;
  ELSE
    PERFORM 1 FROM groups WHERE group_id = v_chat.group_id AND dissolved_at IS NULL FOR SHARE;
    IF NOT FOUND THEN
      RAISE EXCEPTION 'GROUP_DISSOLVED';
    END IF;
    SELECT array_agg(user_id ORDER BY user_id) INTO v_audience
      FROM group_memberships WHERE group_id = v_chat.group_id AND end_message_id IS NULL AND first_message_id <= v_next;
    IF v_audience IS NULL OR NOT (p_sender = ANY(v_audience)) THEN
      RAISE EXCEPTION 'NOT_MEMBER';
    END IF;
  END IF;
  FOREACH v_file IN ARRAY ARRAY[p_file, p_thumbnail] LOOP
    CONTINUE WHEN v_file IS NULL;
    IF NOT EXISTS (
      SELECT 1 FROM files f JOIN uploads u USING (upload_id)
      WHERE f.file_id = v_file AND u.owner_id = p_sender AND u.purpose = 1
    ) THEN
      RAISE EXCEPTION 'PERMISSION_DENIED';
    END IF;
    -- An old file ID cannot restore access once the sender has deleted every visible reference.
    IF EXISTS (SELECT 1 FROM messages WHERE file_id = v_file OR thumbnail_file_id = v_file) THEN
      PERFORM 1 FROM messages m JOIN message_copies c USING (conversation_id, message_id)
        WHERE (m.file_id = v_file OR m.thumbnail_file_id = v_file) AND c.user_id = p_sender AND c.deleted_at IS NULL
        ORDER BY c.conversation_id, c.message_id LIMIT 1 FOR SHARE OF c;
      IF NOT FOUND THEN
        RAISE EXCEPTION 'PERMISSION_DENIED';
      END IF;
    END IF;
  END LOOP;

  UPDATE conversations SET last_message_id = v_next WHERE conversation_id = p_conversation;
  INSERT INTO messages AS m
    (conversation_id, message_id, sender_id, client_message_id, request_digest, kind, body_ciphertext, file_id, thumbnail_file_id, call_id)
  VALUES (p_conversation, v_next, p_sender, p_client_id, p_digest, p_kind, p_body, p_file, p_thumbnail, p_call)
  RETURNING m.sent_at INTO v_sent;
  INSERT INTO message_copies (user_id, conversation_id, message_id)
    SELECT member, p_conversation, v_next FROM unnest(v_audience) AS audience(member);
  FOREACH v_user IN ARRAY v_audience LOOP
    PERFORM append_event(v_user, 1, p_conversation, v_next);
  END LOOP;
  RETURN QUERY SELECT v_next, v_sent;
END;
$$;

-- Process explicit IDs only. A read implies delivery, and late receipts cannot regress either state.
CREATE FUNCTION ripple.record_receipts(
  p_user integer, p_conversation bigint, p_ids bigint[], p_read boolean
) RETURNS void
LANGUAGE plpgsql SET search_path = pg_catalog, ripple, pg_temp AS $$
DECLARE
  v_event record;
  v_now timestamptz;
BEGIN
  IF p_read IS NULL OR coalesce(cardinality(p_ids), 0) NOT BETWEEN 1 AND 256
     OR EXISTS (SELECT 1 FROM unnest(p_ids) id WHERE id IS NULL OR id <= 0) THEN
    RAISE EXCEPTION 'INVALID_ARGUMENT';
  END IF;
  PERFORM 1 FROM conversations WHERE conversation_id = p_conversation FOR UPDATE;
  IF EXISTS (
    SELECT 1 FROM unnest(p_ids) AS requested(id)
    WHERE NOT EXISTS (
      SELECT 1 FROM message_copies c JOIN messages m USING (conversation_id, message_id)
      WHERE c.user_id = p_user AND c.conversation_id = p_conversation AND c.message_id = requested.id
        AND c.deleted_at IS NULL AND m.sender_id <> p_user
    )
  ) THEN
    RAISE EXCEPTION 'NOT_FOUND';
  END IF;
  v_now := clock_timestamp();
  FOR v_event IN
    WITH changed AS (
      UPDATE message_copies c SET
        delivered_at = coalesce(c.delivered_at, v_now),
        read_at = CASE WHEN p_read THEN greatest(c.delivered_at, v_now) ELSE c.read_at END
      FROM messages m
      WHERE c.user_id = p_user AND c.conversation_id = p_conversation AND c.message_id = ANY(p_ids)
        AND m.conversation_id = c.conversation_id AND m.message_id = c.message_id
        AND c.deleted_at IS NULL AND m.sender_id <> p_user
        AND ((p_read AND c.read_at IS NULL) OR (NOT p_read AND c.delivered_at IS NULL))
      RETURNING c.message_id, m.sender_id
    )
    SELECT a.user_id, changed.message_id FROM changed
    JOIN message_copies a ON a.conversation_id = p_conversation AND a.message_id = changed.message_id
      AND a.user_id IN (p_user, changed.sender_id) AND a.deleted_at IS NULL
    ORDER BY a.user_id, changed.message_id
  LOOP
    PERFORM append_event(v_event.user_id, 2, p_conversation, v_event.message_id, p_user);
  END LOOP;
END;
$$;

CREATE FUNCTION ripple.delete_messages(p_user integer, p_conversation bigint, p_ids bigint[]) RETURNS SETOF bigint
LANGUAGE plpgsql SET search_path = pg_catalog, ripple, pg_temp AS $$
DECLARE
  v_id bigint;
BEGIN
  IF coalesce(cardinality(p_ids), 0) NOT BETWEEN 1 AND 256
     OR EXISTS (SELECT 1 FROM unnest(p_ids) id WHERE id IS NULL OR id <= 0) THEN
    RAISE EXCEPTION 'INVALID_ARGUMENT';
  END IF;
  PERFORM 1 FROM conversations WHERE conversation_id = p_conversation FOR UPDATE;
  FOR v_id IN
    UPDATE message_copies SET deleted_at = clock_timestamp()
    WHERE user_id = p_user AND conversation_id = p_conversation AND message_id = ANY(p_ids) AND deleted_at IS NULL
    RETURNING message_id
  LOOP
    PERFORM append_event(p_user, 3, p_conversation, v_id);
    RETURN NEXT v_id;
  END LOOP;
END;
$$;

-- Scope every read to the authenticated user, including file and receipt queries.
CREATE VIEW ripple.visible_messages AS
SELECT c.user_id, m.conversation_id, m.message_id, m.sender_id, m.client_message_id,
       m.kind, m.body_ciphertext, m.file_id, m.thumbnail_file_id, m.call_id, m.sent_at, c.delivered_at, c.read_at
FROM ripple.message_copies c JOIN ripple.messages m USING (conversation_id, message_id)
WHERE c.deleted_at IS NULL;

CREATE VIEW ripple.visible_attachments AS
SELECT m.user_id, m.conversation_id, m.message_id, f.file_id, u.metadata_ciphertext, u.size_bytes, u.sha256
FROM ripple.visible_messages m JOIN ripple.files f ON f.file_id IN (m.file_id, m.thumbnail_file_id)
JOIN ripple.uploads u USING (upload_id);

CREATE VIEW ripple.author_receipts AS
SELECT m.user_id, m.conversation_id, m.message_id, c.user_id AS recipient_id, c.delivered_at, c.read_at
FROM ripple.visible_messages m JOIN ripple.message_copies c USING (conversation_id, message_id)
WHERE m.user_id = m.sender_id AND c.user_id <> m.sender_id;

-- Preserve sequence continuity by replaying deleted records as idempotent deletion events.
CREATE FUNCTION ripple.read_sync(p_user integer, p_after bigint, p_limit integer) RETURNS SETOF ripple.sync_events
LANGUAGE plpgsql STABLE SET search_path = pg_catalog, ripple, pg_temp AS $$
BEGIN
  IF p_after IS NULL OR p_after < 0 OR coalesce(p_limit, 0) NOT BETWEEN 1 AND 256 THEN
    RAISE EXCEPTION 'INVALID_ARGUMENT';
  END IF;
  IF p_after > coalesce((SELECT last_seq FROM sync_heads WHERE user_id = p_user), 0) THEN
    RAISE EXCEPTION 'CURSOR_EXPIRED';
  END IF;
  RETURN QUERY
  SELECT e.user_id, e.sync_seq, CASE WHEN c.deleted_at IS NOT NULL THEN 3::smallint ELSE e.kind END,
         e.conversation_id, e.message_id, CASE WHEN c.deleted_at IS NULL THEN e.recipient_id END,
         e.payload_ciphertext, e.created_at
  FROM sync_events e
  LEFT JOIN message_copies c USING (user_id, conversation_id, message_id)
  WHERE e.user_id = p_user AND e.sync_seq > p_after
  ORDER BY e.sync_seq LIMIT p_limit;
END;
$$;

REVOKE EXECUTE ON ALL FUNCTIONS IN SCHEMA ripple FROM PUBLIC;
