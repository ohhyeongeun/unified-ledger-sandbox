FROM python:3.12-slim
WORKDIR /app
COPY stack/requirements.txt .
RUN pip install --no-cache-dir -r requirements.txt
COPY unified_ledger/ unified_ledger/
COPY ledger_bridge/ ledger_bridge/
COPY stack/ stack/
RUN useradd -m bridge && mkdir /state && chown bridge /state
USER bridge
CMD ["uvicorn","stack.api:app","--host","0.0.0.0","--port","8000"]
