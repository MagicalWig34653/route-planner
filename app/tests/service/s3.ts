// Creates a bucket at the S3 stand-in: the one request the service never sends itself (AWS Signature 4).
import { createHash, createHmac } from 'node:crypto';

export const S3 = { endpoint: process.env.TEST_S3_ENDPOINT ?? 'http://127.0.0.1:33318', region: 'us-east-1', access_key: 'test', secret_key: 'test-secret' };

const hash = (text: string) => createHash('sha256').update(text).digest('hex');
const mac = (key: string | Buffer, text: string) => createHmac('sha256', key).update(text).digest();

export async function createBucket(name: string) {
  const time = new Date().toISOString().replace(/[-:]|\.\d+/g, ''), day = time.slice(0, 8);
  const headers = 'host;x-amz-content-sha256;x-amz-date', scope = `${day}/${S3.region}/s3/aws4_request`;
  const request = `PUT\n/${name}\n\nhost:${new URL(S3.endpoint).host}\nx-amz-content-sha256:${hash('')}\nx-amz-date:${time}\n\n${headers}\n${hash('')}`;
  const key = [day, S3.region, 's3', 'aws4_request'].reduce<string | Buffer>(mac, `AWS4${S3.secret_key}`);
  const signature = mac(key, `AWS4-HMAC-SHA256\n${time}\n${scope}\n${hash(request)}`).toString('hex');
  const answer = await fetch(`${S3.endpoint}/${name}`, {
    method: 'PUT',
    headers: { 'x-amz-content-sha256': hash(''), 'x-amz-date': time, authorization: `AWS4-HMAC-SHA256 Credential=${S3.access_key}/${scope}, SignedHeaders=${headers}, Signature=${signature}` },
  });
  if (!answer.ok) throw new Error(`no bucket: ${await answer.text()}`);
}
