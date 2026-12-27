// The plain S3 API, signed by curl.
import { createHash } from "node:crypto";

import { s3 } from "./config.mjs";
import { DevError } from "./errors.mjs";
import { exec, lastLines } from "./exec.mjs";

const encode = (value) =>
  encodeURIComponent(value).replace(
    /[!'()*]/g,
    (c) => `%${c.charCodeAt(0).toString(16).toUpperCase()}`,
  );

async function send(method, bucket, { key, query = {} } = {}) {
  const path = [bucket, ...(key === undefined ? [] : key.split("/"))].map(encode).join("/");
  // Sorted, as the signature needs them.
  const search = Object.entries(query)
    .map(([name, value]) => `${encode(name)}=${encode(value)}`)
    .toSorted()
    .join("&");
  const url = `${s3.endpoint}/${path}${search ? `?${search}` : ""}`;
  const empty = createHash("sha256").update("").digest("hex");
  const result = await exec("curl", [
    "--silent",
    "--show-error",
    "--path-as-is",
    "--max-time",
    "30",
    "--aws-sigv4",
    `aws:amz:${s3.region}:s3`,
    "--user",
    `${s3.accessKey}:${s3.secretKey}`,
    "--header",
    `x-amz-content-sha256: ${empty}`,
    ...(method === "HEAD" ? ["--head"] : ["--request", method]),
    "--write-out",
    "\n%{http_code}",
    url,
  ]);
  if (result.code !== 0) throw new DevError(`S3: ${lastLines(result.stderr, 2)}`);
  const cut = result.stdout.lastIndexOf("\n");
  return { status: Number(result.stdout.slice(cut + 1)), body: result.stdout.slice(0, cut) };
}

function expect(response, statuses, what) {
  if (statuses.includes(response.status)) return response;
  throw new DevError(`S3 couldn't ${what} (${response.status}): ${lastLines(response.body, 3)}`);
}

const unescapeXml = (value) =>
  value
    .replaceAll("&lt;", "<")
    .replaceAll("&gt;", ">")
    .replaceAll("&quot;", '"')
    .replaceAll("&apos;", "'")
    .replaceAll("&amp;", "&");

export function tags(xml, name) {
  return [...xml.matchAll(new RegExp(`<${name}>([^<]*)</${name}>`, "g"))].map((found) =>
    unescapeXml(found[1]),
  );
}

export async function bucketExists(bucket) {
  const response = expect(await send("HEAD", bucket), [200, 404], `look up ${bucket}`);
  return response.status === 200;
}

export async function createBucket(bucket) {
  expect(await send("PUT", bucket), [200], `create ${bucket}`);
}

export async function putObject(bucket, key) {
  expect(await send("PUT", bucket, { key }), [200], `write to ${bucket}`);
}

export async function listKeys(bucket, pageSize = 1000) {
  const keys = [];
  let token;
  do {
    const query = { "list-type": "2", "encoding-type": "url", "max-keys": String(pageSize) };
    if (token) query["continuation-token"] = token;
    const { body } = expect(await send("GET", bucket, { query }), [200], `list ${bucket}`);
    for (const key of tags(body, "Key")) keys.push(decodeURIComponent(key.replaceAll("+", " ")));
    token =
      tags(body, "IsTruncated")[0] === "true" ? tags(body, "NextContinuationToken")[0] : undefined;
  } while (token);
  return keys;
}

async function abortUploads(bucket) {
  for (;;) {
    const response = await send("GET", bucket, { query: { uploads: "" } });
    const { body } = expect(response, [200], `list the uploads of ${bucket}`);
    const uploads = [...body.matchAll(/<Upload>([\s\S]*?)<\/Upload>/g)];
    for (const [, upload] of uploads) {
      const options = {
        key: tags(upload, "Key")[0],
        query: { uploadId: tags(upload, "UploadId")[0] },
      };
      expect(await send("DELETE", bucket, options), [204, 404], `abort an upload in ${bucket}`);
    }
    if (uploads.length === 0 || tags(body, "IsTruncated")[0] !== "true") return;
  }
}

export async function deleteBucket(bucket) {
  if (!(await bucketExists(bucket))) return;
  await abortUploads(bucket);
  const keys = await listKeys(bucket);
  for (let start = 0; start < keys.length; start += 8) {
    await Promise.all(
      keys.slice(start, start + 8).map(async (key) => {
        expect(await send("DELETE", bucket, { key }), [200, 204, 404], `empty ${bucket}`);
      }),
    );
  }
  expect(await send("DELETE", bucket), [204, 404], `delete ${bucket}`);
}
