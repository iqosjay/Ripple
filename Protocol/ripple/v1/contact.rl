module contact;
import common;
import user;

enum ContactState {
  unspecified = 0
  pending = 1
  accepted = 2
  rejected = 3
  removed = 4
};

contact flags:#
  application_id:long
  applicant_id:int
  target_id:int
  peer:flags.0?User
  state:ContactState
  updated_at:long
  // Private to the viewer. The peer profile always contains the original nickname.
  remark:string
= Contact;

listContactsResponse flags:# contacts:Vector<Contact> page:flags.0?PageInfo = ListContactsResponse;

requestContactResponse flags:# contact:flags.0?Contact = RequestContactResponse;

decideContactResponse flags:# contact:flags.0?Contact = DecideContactResponse;

removeContactResponse = RemoveContactResponse;

setContactRemarkResponse = SetContactRemarkResponse;

contactChanged flags:# contact:flags.0?Contact = ContactChanged;

---functions---

listContacts flags:# pagination:flags.0?SnapshotPage watch_changes:Bool = ListContactsResponse;

requestContact operation_id:bytes target_id:int = RequestContactResponse;

decideContact flags:# operation_id:bytes application_id:long accept:flags.0?Bool = DecideContactResponse;

removeContact operation_id:bytes peer_id:int = RemoveContactResponse;

// Assign a private name to an accepted contact. An empty value clears the name.
setContactRemark peer_id:int remark:string = SetContactRemarkResponse;
