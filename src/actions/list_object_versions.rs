use std::borrow::Cow;
use std::io::{BufReader, Read};
use std::time::Duration;

use jiff::Timestamp;
use serde::Deserialize;
use url::Url;

use crate::actions::Method;
use crate::actions::S3Action;
use crate::signing::sign;
use crate::{Bucket, Credentials, Map};

/// List all object versions in the bucket.
///
/// Returns both object versions and delete markers. If `next_key_marker` is
/// `Some`, the response is truncated and the rest of the list can be retrieved
/// by reusing the action with `key-marker` and `version-id-marker` set to
/// the values received in the previous response.
///
/// Find out more about `ListObjectVersions` from the [AWS API Reference][api]
///
/// [api]: https://docs.aws.amazon.com/AmazonS3/latest/API/API_ListObjectVersions.html
#[derive(Debug, Clone)]
pub struct ListObjectVersions<'a> {
    bucket: &'a Bucket,
    credentials: Option<&'a Credentials>,

    query: Map<'a>,
    headers: Map<'a>,
}

/// Parsed response from `ListObjectVersions`.
#[derive(Debug, Clone, Deserialize)]
pub struct ListObjectVersionsResponse {
    #[serde(rename = "Version")]
    #[serde(default)]
    pub versions: Vec<ObjectVersion>,

    #[serde(rename = "DeleteMarker")]
    #[serde(default)]
    pub delete_markers: Vec<DeleteMarker>,

    #[serde(rename = "NextKeyMarker")]
    pub next_key_marker: Option<String>,

    #[serde(rename = "NextVersionIdMarker")]
    pub next_version_id_marker: Option<String>,
}

/// An object version entry.
#[derive(Debug, Clone, Deserialize)]
pub struct ObjectVersion {
    #[serde(rename = "ETag")]
    pub etag: Option<String>,

    #[serde(rename = "Key")]
    pub key: String,

    #[serde(rename = "LastModified")]
    pub last_modified: String,

    #[serde(rename = "Size")]
    pub size: Option<u64>,

    #[serde(rename = "VersionId")]
    pub version_id: Option<String>,

    #[serde(rename = "IsLatest")]
    pub is_latest: Option<bool>,
}

/// A delete marker entry.
#[derive(Debug, Clone, Deserialize)]
pub struct DeleteMarker {
    #[serde(rename = "Key")]
    pub key: String,

    #[serde(rename = "LastModified")]
    pub last_modified: String,

    #[serde(rename = "VersionId")]
    pub version_id: Option<String>,

    #[serde(rename = "IsLatest")]
    pub is_latest: Option<bool>,
}

impl<'a> ListObjectVersions<'a> {
    #[must_use]
    pub fn new(bucket: &'a Bucket, credentials: Option<&'a Credentials>) -> Self {
        let mut query = Map::new();
        query.insert("versions", "");

        Self {
            bucket,
            credentials,

            query,
            headers: Map::new(),
        }
    }

    /// Limits the response to keys that begin with the specified prefix.
    pub fn with_prefix(&mut self, prefix: impl Into<Cow<'a, str>>) {
        self.query_mut().insert("prefix", prefix);
    }

    /// Specifies the key to start with when listing objects.
    pub fn with_key_marker(&mut self, key_marker: impl Into<Cow<'a, str>>) {
        self.query_mut().insert("key-marker", key_marker);
    }

    /// Specifies the object version to start with when listing objects.
    pub fn with_version_id_marker(&mut self, version_id_marker: impl Into<Cow<'a, str>>) {
        self.query_mut()
            .insert("version-id-marker", version_id_marker);
    }

    /// Sets the maximum number of keys returned in the response.
    pub fn with_max_keys(&mut self, max_keys: usize) {
        self.query_mut().insert("max-keys", max_keys.to_string());
    }

    /// Parse the XML response from S3 into a struct.
    ///
    /// # Errors
    ///
    /// Returns an error if the XML response could not be parsed.
    pub fn parse_response(
        s: impl AsRef<[u8]>,
    ) -> Result<ListObjectVersionsResponse, quick_xml::DeError> {
        Self::parse_response_from_reader(&mut s.as_ref())
    }

    /// Parse the XML response from S3 into a struct.
    ///
    /// # Errors
    ///
    /// Returns an error if the XML response could not be parsed.
    pub fn parse_response_from_reader(
        s: impl Read,
    ) -> Result<ListObjectVersionsResponse, quick_xml::DeError> {
        quick_xml::de::from_reader(BufReader::new(s))
    }
}

impl<'a> S3Action<'a> for ListObjectVersions<'a> {
    const METHOD: Method = Method::Get;

    fn query_mut(&mut self) -> &mut Map<'a> {
        &mut self.query
    }

    fn headers_mut(&mut self) -> &mut Map<'a> {
        &mut self.headers
    }

    fn sign_with_time(&self, expires_in: Duration, time: &Timestamp) -> Url {
        let url = self.bucket.base_url().clone();

        match self.credentials {
            Some(credentials) => sign(
                time,
                Self::METHOD,
                url,
                credentials.key(),
                credentials.secret(),
                credentials.token(),
                self.bucket.region(),
                expires_in.as_secs(),
                self.query.iter(),
                self.headers.iter(),
            ),
            None => crate::signing::util::add_query_params(url, self.query.iter()),
        }
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::{Bucket, Credentials, UrlStyle};

    #[test]
    fn sign_list_object_versions() {
        // Fri, 24 May 2013 00:00:00 GMT
        let date = Timestamp::from_second(1369353600).unwrap();
        let expires_in = Duration::from_secs(86400);

        let endpoint = "https://s3.amazonaws.com".parse().unwrap();
        let bucket = Bucket::new(
            endpoint,
            UrlStyle::VirtualHost,
            "examplebucket",
            "us-east-1",
        )
        .unwrap();
        let credentials = Credentials::new(
            "AKIAIOSFODNN7EXAMPLE",
            "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY",
        );

        let mut action = ListObjectVersions::new(&bucket, Some(&credentials));
        action.with_prefix("photos/");

        let url = action.sign_with_time(expires_in, &date);
        // Just verify the URL contains the expected query parameters
        let url_str = url.as_str();
        assert!(url_str.contains("versions="));
        assert!(url_str.contains("prefix=photos"));
        assert!(url_str.contains("X-Amz-Algorithm=AWS4-HMAC-SHA256"));
    }

    #[test]
    fn parse_versions_response() {
        let input = r#"
        <?xml version="1.0" encoding="UTF-8"?>
        <ListVersionsResult xmlns="http://s3.amazonaws.com/doc/2006-03-01/">
            <Name>test-bucket</Name>
            <Prefix></Prefix>
            <KeyMarker></KeyMarker>
            <VersionIdMarker></VersionIdMarker>
            <MaxKeys>1000</MaxKeys>
            <IsTruncated>false</IsTruncated>
            <Version>
                <Key>photos/2006/February/sample.jpg</Key>
                <VersionId>yoz3HB.ZhCS_tKVEmIOr7qYyyAaZSKVd</VersionId>
                <IsLatest>true</IsLatest>
                <LastModified>2011-02-26T01:56:20.000Z</LastModified>
                <ETag>"bf1d737a4d46a19f3bced6905cc8b902"</ETag>
                <Size>142863</Size>
                <StorageClass>STANDARD</StorageClass>
            </Version>
            <DeleteMarker>
                <Key>photos/2006/February/sample.jpg</Key>
                <VersionId>03jpff543dhffds434rber92734</VersionId>
                <IsLatest>false</IsLatest>
                <LastModified>2009-10-15T17:05:58.000Z</LastModified>
            </DeleteMarker>
        </ListVersionsResult>
        "#;

        let parsed = ListObjectVersions::parse_response(input).unwrap();
        assert_eq!(parsed.versions.len(), 1);
        assert_eq!(parsed.delete_markers.len(), 1);

        let version = &parsed.versions[0];
        assert_eq!(version.key, "photos/2006/February/sample.jpg");
        assert_eq!(
            version.version_id.as_deref(),
            Some("yoz3HB.ZhCS_tKVEmIOr7qYyyAaZSKVd")
        );
        assert_eq!(version.is_latest, Some(true));
        assert_eq!(version.size, Some(142863));
        assert_eq!(
            version.etag.as_deref(),
            Some("\"bf1d737a4d46a19f3bced6905cc8b902\"")
        );

        let marker = &parsed.delete_markers[0];
        assert_eq!(marker.key, "photos/2006/February/sample.jpg");
        assert_eq!(
            marker.version_id.as_deref(),
            Some("03jpff543dhffds434rber92734")
        );
        assert_eq!(marker.is_latest, Some(false));

        assert!(parsed.next_key_marker.is_none());
        assert!(parsed.next_version_id_marker.is_none());
    }

    #[test]
    fn parse_empty_versions_response() {
        let input = r#"
        <?xml version="1.0" encoding="UTF-8"?>
        <ListVersionsResult xmlns="http://s3.amazonaws.com/doc/2006-03-01/">
            <Name>test-bucket</Name>
            <Prefix></Prefix>
            <KeyMarker></KeyMarker>
            <VersionIdMarker></VersionIdMarker>
            <MaxKeys>1000</MaxKeys>
            <IsTruncated>false</IsTruncated>
        </ListVersionsResult>
        "#;

        let parsed = ListObjectVersions::parse_response(input).unwrap();
        assert!(parsed.versions.is_empty());
        assert!(parsed.delete_markers.is_empty());
        assert!(parsed.next_key_marker.is_none());
        assert!(parsed.next_version_id_marker.is_none());
    }

    #[test]
    fn parse_truncated_response() {
        let input = r#"
        <?xml version="1.0" encoding="UTF-8"?>
        <ListVersionsResult xmlns="http://s3.amazonaws.com/doc/2006-03-01/">
            <Name>test-bucket</Name>
            <Prefix></Prefix>
            <KeyMarker></KeyMarker>
            <VersionIdMarker></VersionIdMarker>
            <MaxKeys>1000</MaxKeys>
            <IsTruncated>true</IsTruncated>
            <NextKeyMarker>next-key</NextKeyMarker>
            <NextVersionIdMarker>next-version</NextVersionIdMarker>
            <Version>
                <Key>file.txt</Key>
                <VersionId>v1</VersionId>
                <IsLatest>true</IsLatest>
                <LastModified>2024-01-01T00:00:00.000Z</LastModified>
                <ETag>"abc123"</ETag>
                <Size>100</Size>
                <StorageClass>STANDARD</StorageClass>
            </Version>
        </ListVersionsResult>
        "#;

        let parsed = ListObjectVersions::parse_response(input).unwrap();
        assert_eq!(parsed.next_key_marker.as_deref(), Some("next-key"));
        assert_eq!(
            parsed.next_version_id_marker.as_deref(),
            Some("next-version")
        );
    }
}
