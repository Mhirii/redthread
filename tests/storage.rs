//! What Redthread asks of a file storage. The same test runs on the one in memory, which the other
//! tests use, and on real ones in the storage check.

use redthread_storage::{Bytes, ObjectError, Objects, S3, S3Settings};
use redthread_tests::MemoryObjects;
use uuid::Uuid;

const PART: usize = 8 * 1024 * 1024;

fn part(seed: u8, length: usize) -> Bytes {
    (0..length)
        .map(|place| (place % 251) as u8 ^ seed)
        .collect::<Vec<u8>>()
        .into()
}

async fn keeps_its_promises(objects: &dyn Objects) {
    let key = format!("{}/files/{}", Uuid::new_v4(), Uuid::new_v4());
    let (first, second, last) = (part(1, PART), part(2, PART), part(3, 1000));
    let whole = [&first[..], &second[..], &last[..]].concat();
    let size = whole.len() as u64;

    // In any order, and one of them twice.
    let upload = objects.start(&key).await.unwrap();
    let third = objects.send_part(&key, &upload, 3, last).await.unwrap();
    let one = objects
        .send_part(&key, &upload, 1, first.clone())
        .await
        .unwrap();
    assert_eq!(
        objects.send_part(&key, &upload, 1, first).await.map(drop),
        Ok(())
    );
    let missing = [(1, one), (3, third.clone())];
    assert!(objects.finish(&key, &upload, &missing).await.is_err());
    assert_eq!(objects.size(&key).await, Ok(None), "not finished yet");

    // The last copy of a part is the one that counts.
    let first = part(1, PART);
    let one = objects.send_part(&key, &upload, 1, first).await.unwrap();
    let two = objects.send_part(&key, &upload, 2, second).await.unwrap();
    let parts = [(1, one), (2, two), (3, third)];
    objects.finish(&key, &upload, &parts).await.unwrap();
    assert_eq!(objects.size(&key).await, Ok(Some(size)));

    // Asked again, it may fail or not, but the file stays.
    let _ = objects.finish(&key, &upload, &parts).await;
    let middle = PART as u64 - 5..PART as u64 + 5;
    let read = objects.read(&key, middle).await.unwrap();
    assert_eq!(read, whole[PART - 5..PART + 5]);
    assert!(objects.read(&key, 0..size).await.unwrap() == whole);

    // Only what is in the folder, however deep, and not its neighbour with a longer name.
    let project = key.split('/').next().unwrap();
    let neighbour = format!("{project}0/files/a");
    let upload = objects.start(&neighbour).await.unwrap();
    let only = objects.send_part(&neighbour, &upload, 1, part(1, 10));
    let only = [(1, only.await.unwrap())];
    objects.finish(&neighbour, &upload, &only).await.unwrap();
    assert_eq!(objects.list(project).await, Ok(vec![key.clone()]));
    objects.delete(&neighbour).await.unwrap();

    // Gone, and fine to ask again.
    for _ in 0..2 {
        assert_eq!(objects.delete(&key).await, Ok(()));
        assert_eq!(objects.size(&key).await, Ok(None));
    }
    assert_eq!(objects.read(&key, 0..5).await, Err(ObjectError::Refused));
    assert_eq!(objects.list(project).await, Ok(Vec::new()));

    let upload = objects.start(&key).await.unwrap();
    objects
        .send_part(&key, &upload, 1, part(4, 10))
        .await
        .unwrap();
    for _ in 0..2 {
        assert_eq!(objects.abandon(&key, &upload).await, Ok(()));
    }
    assert!(
        objects
            .send_part(&key, &upload, 1, part(4, 10))
            .await
            .is_err()
    );
    assert_eq!(objects.size(&key).await, Ok(None));
}

fn real(secret_key: Option<&str>) -> S3 {
    let setting = |name: &str| std::env::var(name).unwrap();
    S3::new(S3Settings {
        endpoint: Some(setting("S3_ENDPOINT")),
        region: "us-east-1".to_owned(),
        bucket: setting("S3_BUCKET"),
        access_key: setting("S3_ACCESS_KEY_ID"),
        secret_key: secret_key.map_or_else(|| setting("S3_SECRET_ACCESS_KEY"), str::to_owned),
        path_style: true,
    })
    .unwrap()
}

#[tokio::test]
async fn the_storage_in_memory_keeps_its_promises() {
    keeps_its_promises(&MemoryObjects::default()).await;
}

#[tokio::test]
#[ignore = "needs an S3 storage: node scripts/storage.mjs"]
async fn s3_keeps_its_promises() {
    keeps_its_promises(&real(None)).await;
}

#[tokio::test]
#[ignore = "needs an S3 storage: node scripts/storage.mjs"]
async fn s3_refuses_a_wrong_key() {
    let objects = real(Some("a-wrong-secret"));
    assert_eq!(objects.start("a/b").await, Err(ObjectError::Refused));
}
