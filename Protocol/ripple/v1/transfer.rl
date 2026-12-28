module transfer;
import common;

enum FilePurpose {
  unspecified = 0
  chat = 1
  user_avatar = 2
  group_avatar = 3
};

fileInfo file_id:bytes name:string mime_type:string size_bytes:ulong sha256:bytes = FileInfo;

beginUploadResponse upload_id:bytes chunk_bytes:uint next_offset:ulong = BeginUploadResponse;

uploadChunkResponse next_offset:ulong = UploadChunkResponse;

getUploadResponse flags:# next_offset:ulong completed:flags.0?FileInfo = GetUploadResponse;

finishUploadResponse flags:# file:flags.0?FileInfo = FinishUploadResponse;

cancelUploadResponse = CancelUploadResponse;

downloadChunkRequestSource.message MessageKey = DownloadChunkRequestSource;
downloadChunkRequestSource.userId int = DownloadChunkRequestSource;
downloadChunkRequestSource.groupId int = DownloadChunkRequestSource;

downloadChunkResponse offset:ulong data:bytes eof:Bool = DownloadChunkResponse;

---functions---

beginUpload
  operation_id:bytes
  purpose:FilePurpose
  name:string
  mime_type:string
  size_bytes:ulong
  sha256:bytes
= BeginUploadResponse;

uploadChunk upload_id:bytes offset:ulong data:bytes = UploadChunkResponse;

getUpload upload_id:bytes = GetUploadResponse;

finishUpload upload_id:bytes = FinishUploadResponse;

cancelUpload upload_id:bytes = CancelUploadResponse;

// Recheck access to the source on every chunk. A file ID alone grants no access.
downloadChunk flags:#
  file_id:bytes
  offset:ulong
  length:uint
  source:flags.0?DownloadChunkRequestSource
= DownloadChunkResponse;
