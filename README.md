# merk-blob-store

`BlobStore` trait + `LocalBlobStore` adapter. GCS and S3 adapters land behind `--features gcs` / `--features s3`.

```rust
use merk_blob_store::{BlobStore, LocalBlobStore};

let store = LocalBlobStore::new("./storage");
store.put("uploads/abc.pdf", &bytes).await?;
let bytes = store.get("uploads/abc.pdf").await?;
```

`signed_put_url` returns `None` for the local adapter — callers should fall back to a REST multipart upload path when the option is empty.

## License

CC0-1.0
