FROM minio/minio:latest

ENV MINIO_ROOT_USER=minioadmin
ENV MINIO_ROOT_PASSWORD=minioadmin

EXPOSE 9000

CMD ["server", "/data", "--console-address", ":9001"]

HEALTHCHECK --interval=5s --timeout=3s --retries=5 \
    CMD mc ready local || exit 1
