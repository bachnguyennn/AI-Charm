# The server for the cloud: Cloudflare hears and thinks, Kokoro speaks in here.
# Build: docker build --platform linux/amd64 -t bmo backend

FROM python:3.12-slim AS voice
ADD --checksum=sha256:554078e536e7f426be00f3bda601307dbc26b3baa3607af962abe61fe167c25c \
    https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models/kokoro-multi-lang-v1_0.tar.bz2 \
    /voice.tar.bz2
# The word lists and other languages stay out.
RUN ["python", "-c", "import tarfile; \
t = tarfile.open('/voice.tar.bz2'); \
keep = ('model.onnx', 'voices.bin', 'tokens.txt', 'LICENSE', 'espeak-ng-data'); \
t.extractall('/all', [m for m in t if m.name.split('/')[1:2] and m.name.split('/')[1] in keep], filter='data')"]

FROM python:3.12-slim
WORKDIR /bmo
COPY requirements.txt requirements-ai.txt ./
RUN pip install --no-cache-dir -r requirements.txt -r requirements-ai.txt
COPY --from=voice /all/kokoro-multi-lang-v1_0 /models/kokoro
COPY app app
COPY SOURCES.txt ./
USER 10001
ENV PYTHONUNBUFFERED=1 BMO_EARS=cloudflare BMO_MIND=cloudflare BMO_MODELS=/models
EXPOSE 8080
# The platform in front of it does the encryption.
CMD ["uvicorn", "app.cloud:app", "--host", "0.0.0.0", "--port", "8080", "--no-access-log"]
