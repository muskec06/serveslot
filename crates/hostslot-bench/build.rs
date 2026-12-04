//! gRPC stubs for the competitor benchmark, generated without protoc.

fn main() {
    let method = |name: &str, route: &str, streaming: bool| {
        let m = tonic_build::manual::Method::builder()
            .name(name)
            .route_name(route)
            .input_type("crate::grpc::Record")
            .output_type("crate::grpc::Ack")
            .codec_path("tonic_prost::ProstCodec");
        if streaming {
            m.client_streaming().build()
        } else {
            m.build()
        }
    };
    let svc = tonic_build::manual::Service::builder()
        .name("Sink")
        .package("bench")
        .method(method("push", "Push", false))
        .method(method("push_stream", "PushStream", true))
        .build();
    tonic_build::manual::Builder::new().compile(&[svc]);
}
