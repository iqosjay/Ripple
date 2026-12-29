// Immutable digest format. Public RPC layouts and transport layers evolve separately.
module profile_edit_v1;
layer 1;

profileEditField slot:uint data:bytes = ProfileEditField;
profileEditIntent fields:Vector<ProfileEditField> = ProfileEditIntent;
