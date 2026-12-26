package com.roy.android.ripple.core;

import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;

public final class DialogReply {
  public static final int PINNED = 1;
  public static final int MUTED = 2;
  public static final int ARCHIVED = 4;
  public static final long KEEP_VISIBILITY = -2;

  public static final class Row {
    public final int room;
    public final long revision;
    public final String draft;
    public final int flags;
    public final long hiddenThrough;

    private Row(final int room, final long revision, final byte[] draft, final int flags, final long hiddenThrough) {
      this.room = room;
      this.revision = revision;
      this.draft = new String(draft, StandardCharsets.UTF_8);
      this.flags = flags;
      this.hiddenThrough = hiddenThrough;
    }
  }

  public final List<Row> rows = new ArrayList<>();
  public int status;
  public boolean more;
  public boolean conflict;

  private void addDialog(final int room, final long revision, final byte[] draft, final int flags, final long hiddenThrough, final boolean more, final boolean conflict) {
    rows.add(new Row(room, revision, draft, flags, hiddenThrough));
    this.more = more;
    this.conflict = conflict;
  }
}
